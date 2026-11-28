//! Owner of Moonlight: hosts from `Moonlight.conf`, mDNS discovery, online check (`serverinfo`),
//! `moonlight list` for the apps, `moonlight pair --pin` and `moonlight stream`. One thread runs the jobs in
//! order, so only one `moonlight` process runs at a time (the queue; a stream holds it until it exits). Replies
//! are `Event`s; the core applies them. Pure parsing is in `moonlight/parse.rs`.

mod pair_wait;
mod parse;
mod stream_wait;

use crate::core::{App, AppsError, Event, Request};
use pair_wait::{wait_pair, PairWait};
use stream_wait::wait_stream;
use mdns_sd::{Receiver as MdnsReceiver, ServiceDaemon, ServiceEvent};
use parse::{parse_apps_csv, parse_conf, status_is_ok, ConfHost};
use std::collections::{BTreeMap, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// GameStream service announced by Sunshine and GeForce Experience.
pub const SERVICE_TYPE: &str = "_nvstream._tcp.local.";
/// Port of the GameStream HTTP server (`serverinfo`).
pub const SERVER_PORT: u16 = 47989;
const ONLINE_TIMEOUT: Duration = Duration::from_millis(800);
/// Hosts are re-read this often while Luna is idle in the queue.
const REFRESH_EVERY: Duration = Duration::from_secs(10);
/// Output of the Moonlight processes (pair, stream, list's stderr and exit code) goes here, appended.
const MOONLIGHT_LOG: &str = "/tmp/moonlight.log";
/// While `moonlight list` runs, its exit is looked for this often.
const LIST_POLL: Duration = Duration::from_millis(50);
/// After `moonlight list` exits, its output is read for at most this long: a child of it that inherited the pipes
/// and keeps them open must not hold the owner.
const PIPE_GRACE: Duration = Duration::from_secs(2);

/// From `[config]`: the Moonlight command, the `Moonlight.conf` path (`None` without HOME), how long a pairing
/// may run (`pair_timeout_s`) and how long a list of apps may run (`list_timeout_s`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub bin: String,
    pub conf: Option<PathBuf>,
    pub pair_timeout: Duration,
    pub list_timeout: Duration,
}

/// Starts the owner thread. Returns the request end (core → owner) and the event end (owner → bridge).
pub fn spawn(settings: Settings) -> (Sender<Request>, Receiver<Event>) {
    let (req_tx, req_rx) = mpsc::channel();
    let (ev_tx, ev_rx) = mpsc::channel();
    let spawned = thread::Builder::new()
        .name("luna-moonlight".into())
        .spawn(move || run(settings, req_rx, ev_tx));
    if let Err(e) = spawned {
        eprintln!("luna: moonlight thread: {e}");
    }
    (req_tx, ev_rx)
}

fn run(settings: Settings, jobs: Receiver<Request>, out: Sender<Event>) {
    let discovery = Discovery::start();
    let mut refresh = Refresh { settings: &settings, discovery, found: BTreeMap::new() };
    refresh.run(&out);
    // Requests that arrive while a pairing runs wait here, in order, and are served after it.
    let mut waiting: VecDeque<Request> = VecDeque::new();
    loop {
        let next = waiting.pop_front().map(Ok).unwrap_or_else(|| jobs.recv_timeout(REFRESH_EVERY));
        let sent = match next {
            Ok(Request::RefreshHosts) | Err(RecvTimeoutError::Timeout) => {
                refresh.run(&out);
                true
            }
            Ok(Request::ListApps { address }) => {
                let result = list_apps(&settings.bin, &address, settings.list_timeout, Path::new(MOONLIGHT_LOG));
                out.send(Event::Apps { address, result }).is_ok()
            }
            Ok(Request::Pair { address }) => match pair(&settings, &address, &out, &jobs, &mut waiting) {
                // The hosts are read again so the card shows the new state.
                Ok(PairEnd::Ended) => refresh.run(&out),
                Ok(PairEnd::Cancelled) => true,
                Err(()) => false,
            },
            Ok(Request::Stream { address, app }) => {
                let (started, quit) = stream(&settings.bin, &address, &app, &jobs, &mut waiting);
                if let Some(host) = quit {
                    quit_game(&settings.bin, &host);
                }
                out.send(Event::StreamEnded { started }).is_ok()
            }
            // Asked without a stream running (the overlay asks only while one runs): the quit alone.
            Ok(Request::QuitGame { address }) => {
                quit_game(&settings.bin, &address);
                true
            }
            // Other requests belong to other owners.
            Ok(_) => true,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if !sent {
            return;
        }
    }
}

/// mDNS browse for the GameStream service. Without it (no network, no multicast) the owner still
/// works with the hosts in `Moonlight.conf`.
struct Discovery {
    _daemon: ServiceDaemon,
    events: MdnsReceiver<ServiceEvent>,
}

impl Discovery {
    fn start() -> Option<Discovery> {
        let daemon = match ServiceDaemon::new() {
            Ok(d) => d,
            Err(e) => {
                eprintln!("luna: mdns unavailable: {e}");
                return None;
            }
        };
        match daemon.browse(SERVICE_TYPE) {
            Ok(events) => Some(Discovery { _daemon: daemon, events }),
            Err(e) => {
                eprintln!("luna: mdns browse: {e}");
                None
            }
        }
    }
}

/// State of the host read: hosts found by mDNS are kept between reads (address → instance name).
struct Refresh<'a> {
    settings: &'a Settings,
    discovery: Option<Discovery>,
    found: BTreeMap<String, String>,
}

impl Refresh<'_> {
    /// Re-reads everything: conf hosts first, then mDNS hosts that are not in the conf. Each one is
    /// checked with `serverinfo` for the online state.
    fn run(&mut self, out: &Sender<Event>) -> bool {
        self.drain_discovery();
        let conf_hosts = match self.settings.conf.as_deref() {
            Some(path) => read_conf(path),
            None => Vec::new(),
        };
        let mut hosts: Vec<crate::core::Host> = conf_hosts
            .into_iter()
            .map(|c| crate::core::Host {
                online: serverinfo_ok(&c.address),
                name: c.name,
                address: c.address,
                paired: c.paired,
            })
            .collect();
        for (address, name) in &self.found {
            if hosts.iter().any(|h| &h.address == address) {
                continue;
            }
            hosts.push(crate::core::Host {
                name: name.clone(),
                address: address.clone(),
                paired: false,
                online: serverinfo_ok(address),
            });
        }
        out.send(Event::Hosts(hosts)).is_ok()
    }

    fn drain_discovery(&mut self) {
        let Some(discovery) = &self.discovery else { return };
        while let Ok(event) = discovery.events.try_recv() {
            if let ServiceEvent::ServiceResolved(info) = event {
                let name = info
                    .get_fullname()
                    .strip_suffix(SERVICE_TYPE)
                    .map(|n| n.trim_end_matches('.').to_string())
                    .unwrap_or_else(|| info.get_fullname().to_string());
                for ip in info.get_addresses_v4() {
                    self.found.insert(ip.to_string(), name.clone());
                }
            }
        }
    }
}

/// Reads the hosts of `Moonlight.conf`. A missing file means no conf hosts; other errors are logged.
fn read_conf(path: &Path) -> Vec<ConfHost> {
    match fs::read_to_string(path) {
        Ok(text) => parse_conf(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => {
            eprintln!("luna: moonlight conf {}: {e}", path.display());
            Vec::new()
        }
    }
}

/// `GET /serverinfo` on the host. Any 200 answer means the host is online.
pub fn serverinfo_ok(address: &str) -> bool {
    if address.is_empty() || address.starts_with('-') {
        return false;
    }
    let Some(target) = format!("{address}:{SERVER_PORT}").to_socket_addrs().ok().and_then(|mut a| a.next()) else {
        return false;
    };
    let Ok(mut stream) = TcpStream::connect_timeout(&target, ONLINE_TIMEOUT) else { return false };
    let _ = stream.set_read_timeout(Some(ONLINE_TIMEOUT));
    let _ = stream.set_write_timeout(Some(ONLINE_TIMEOUT));
    let request = format!("GET /serverinfo HTTP/1.0\r\nHost: {address}\r\nConnection: close\r\n\r\n");
    if stream.write_all(request.as_bytes()).is_err() {
        return false;
    }
    let mut head = [0u8; 64];
    let n = stream.read(&mut head).unwrap_or(0);
    status_is_ok(&head[..n])
}

/// `moonlight list <address> --csv`. Exit 255 means not paired or unreachable. The list may run for `timeout`: past
/// it, the process is killed and the answer is `TimedOut`. Its stderr and exit code are appended to `log`, and the
/// duration goes to stderr (the Luna log).
fn list_apps(bin: &str, address: &str, timeout: Duration, log: &Path) -> Result<Vec<App>, AppsError> {
    if address.starts_with('-') {
        return Err(AppsError::Failed); // never let an address be read as an option
    }
    let started = Instant::now();
    let result = run_list(bin, address, timeout, log);
    let outcome = match &result {
        Ok(apps) => format!("{} apps", apps.len()),
        Err(e) => format!("{e:?}"),
    };
    eprintln!("luna: moonlight list {address}: {outcome} in {} ms", started.elapsed().as_millis());
    result
}

/// The child of `list_apps`: spawned with its pipes, its exit polled against the deadline, its output read by threads
/// so a pipe held open by a grandchild cannot block the owner.
fn run_list(bin: &str, address: &str, timeout: Duration, log: &Path) -> Result<Vec<App>, AppsError> {
    let spawned = Command::new(bin)
        .args(["list", address, "--csv"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(e) => {
            eprintln!("luna: moonlight {bin}: {e}");
            return Err(AppsError::Failed);
        }
    };
    let stdout = read_in_thread(child.stdout.take());
    let stderr = read_in_thread(child.stderr.take());
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                let stderr = stderr.recv_timeout(PIPE_GRACE).unwrap_or_default();
                append_log(
                    log,
                    &format!(
                        "moonlight list {address}: no answer in {} s, killed\n{}",
                        timeout.as_secs(),
                        String::from_utf8_lossy(&stderr)
                    ),
                );
                return Err(AppsError::TimedOut);
            }
            Ok(None) => thread::sleep(LIST_POLL),
            Err(e) => {
                eprintln!("luna: moonlight list wait: {e}");
                let _ = child.kill();
                let _ = child.wait();
                return Err(AppsError::Failed);
            }
        }
    };
    // One grace window for both pipes: a grandchild holds both, and they must not add up.
    let grace_end = Instant::now() + PIPE_GRACE;
    let stderr = stderr.recv_timeout(grace_end.saturating_duration_since(Instant::now())).unwrap_or_default();
    append_log(
        log,
        &format!(
            "moonlight list {address}: exit {}\n{}",
            describe_exit(&status),
            String::from_utf8_lossy(&stderr)
        ),
    );
    // Output still open after the child exited: a grandchild holds the pipe. The list is not trusted.
    let Ok(stdout) = stdout.recv_timeout(grace_end.saturating_duration_since(Instant::now())) else {
        eprintln!("luna: moonlight list {address}: output kept open after exit");
        return Err(AppsError::Failed);
    };
    match status.code() {
        Some(255) => Err(AppsError::Unreachable),
        _ if !status.success() => Err(AppsError::Failed),
        _ => Ok(parse_apps_csv(&String::from_utf8_lossy(&stdout))),
    }
}

/// Reads a pipe to its end on its own thread. The result comes back on the channel once the pipe is closed (an empty
/// result when there is no pipe). A thread whose pipe a grandchild keeps open stays until that closes.
fn read_in_thread<R: Read + Send + 'static>(pipe: Option<R>) -> Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        let _ = tx.send(bytes);
    });
    rx
}

fn describe_exit(status: &ExitStatus) -> String {
    status.code().map_or_else(|| "killed by a signal".to_string(), |c| c.to_string())
}

/// Appends text to the Moonlight log. If the log cannot be opened, the text is dropped.
fn append_log(log: &Path, text: &str) {
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(log) {
        let _ = file.write_all(text.as_bytes());
    }
}

/// How a pairing ended. `Ended`: the process exited (its exit code is not used) or timed out; the hosts are read
/// again. `Cancelled`: the user cancelled, so nothing is sent.
enum PairEnd {
    Ended,
    Cancelled,
}

/// Pairs a host: makes the PIN, runs `moonlight pair <host> --pin N` and waits for it (see `wait_pair`). When it
/// exits, reads `srvcert` of that host again. `Err` means the core is gone.
fn pair(
    settings: &Settings,
    address: &str,
    out: &Sender<Event>,
    jobs: &Receiver<Request>,
    waiting: &mut VecDeque<Request>,
) -> Result<PairEnd, ()> {
    let pin = make_pin();
    out.send(Event::PairPin { address: address.to_string(), pin: pin.clone() }).map_err(|_| ())?;
    if address.starts_with('-') {
        eprintln!("luna: pair: address starts with '-'");
    } else {
        let spawned = Command::new(&settings.bin)
            .args(pair_args(address, &pin))
            .stdin(Stdio::null())
            .stdout(moonlight_log())
            .stderr(moonlight_log())
            .spawn();
        match spawned {
            Ok(mut child) => match wait_pair(&mut child, jobs, waiting, settings.pair_timeout) {
                PairWait::Exited => {}
                PairWait::Cancelled => return Ok(PairEnd::Cancelled),
                PairWait::TimedOut => {
                    out.send(Event::PairTimedOut { address: address.to_string() }).map_err(|_| ())?;
                    return Ok(PairEnd::Ended);
                }
            },
            Err(e) => eprintln!("luna: moonlight {}: {e}", settings.bin),
        }
    }
    let paired = is_paired(settings.conf.as_deref(), address);
    out.send(Event::PairResult { address: address.to_string(), paired }).map_err(|_| ())?;
    if paired {
        out.send(Event::ConfigDirty).map_err(|_| ())?;
    }
    Ok(PairEnd::Ended)
}


/// Runs `moonlight stream <host> "<app>"` and waits for it (`wait_stream`). Returns whether the process started
/// (`false` only when it could not be started; the exit code is not used) and the host to quit after it, if asked.
fn stream(
    bin: &str,
    address: &str,
    app: &str,
    jobs: &Receiver<Request>,
    waiting: &mut VecDeque<Request>,
) -> (bool, Option<String>) {
    if address.starts_with('-') || app.starts_with('-') {
        return (false, None); // never let a value be read as an option
    }
    match Command::new(bin)
        .args(stream_args(address, app))
        .stdin(Stdio::null())
        .stdout(moonlight_log())
        .stderr(moonlight_log())
        .spawn()
    {
        Ok(mut child) => (true, wait_stream(&mut child, jobs, waiting, terminate)),
        Err(e) => {
            eprintln!("luna: moonlight {bin}: {e}");
            (false, None)
        }
    }
}

/// SIGTERM to the local `moonlight stream` (the game keeps running on the PC).
fn terminate(child: &Child) {
    let _ = Command::new("kill").args(["-TERM", &child.id().to_string()]).status();
}

/// `moonlight quit <host>`: the game closes on the PC. Its output goes to the Moonlight log.
fn quit_game(bin: &str, address: &str) {
    if address.starts_with('-') {
        return;
    }
    let status = Command::new(bin)
        .args(quit_args(address))
        .stdin(Stdio::null())
        .stdout(moonlight_log())
        .stderr(moonlight_log())
        .status();
    if let Err(e) = status {
        eprintln!("luna: moonlight {bin}: {e}");
    }
}

/// Arguments of `moonlight quit`: the host.
pub fn quit_args(address: &str) -> [&str; 2] {
    ["quit", address]
}

/// Arguments of `moonlight pair`: the PIN is shown on screen for the user, so it is not a secret.
pub fn pair_args<'a>(address: &'a str, pin: &'a str) -> [&'a str; 4] {
    ["pair", address, "--pin", pin]
}

/// Arguments of `moonlight stream`: the app by name.
pub fn stream_args<'a>(address: &'a str, app: &'a str) -> [&'a str; 3] {
    ["stream", address, app]
}

/// True when `Moonlight.conf` has a host with that address and a `srvcert`.
fn is_paired(conf: Option<&Path>, address: &str) -> bool {
    conf.is_some_and(|path| read_conf(path).iter().any(|h| h.paired && h.address == address))
}

/// Four decimal digits from the kernel's random source (the clock if that is not readable).
pub fn make_pin() -> String {
    let mut bytes = [0u8; 4];
    let from_urandom = File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes)).is_ok();
    let n = if from_urandom {
        u32::from_le_bytes(bytes)
    } else {
        SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.subsec_nanos())
    };
    format!("{:04}", n % 10_000)
}

/// Stdio that appends to the Moonlight log; if the log cannot be opened, the output is dropped.
fn moonlight_log() -> Stdio {
    match OpenOptions::new().create(true).append(true).open(MOONLIGHT_LOG) {
        Ok(file) => Stdio::from(file),
        Err(_) => Stdio::null(),
    }
}

#[cfg(test)]
mod tests;

/// A real child for the tests of the owner's waits (spawned here, the owner of the processes).
#[cfg(test)]
fn spawn_child(program: &str, args: &[&str]) -> Child {
    Command::new(program).args(args).spawn().unwrap()
}
