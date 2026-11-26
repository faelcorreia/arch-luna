//! Owner of Moonlight: hosts from `Moonlight.conf`, mDNS discovery, online check (`serverinfo`),
//! `moonlight list` for the apps, `moonlight pair --pin` and `moonlight stream`. One thread runs the jobs in
//! order, so only one `moonlight` process runs at a time (the queue; a stream holds it until it exits). Replies
//! are `Event`s; the core applies them. Pure parsing is in `moonlight/parse.rs`.

mod pair_wait;
mod parse;

use crate::core::{App, AppsError, Event, Request};
use pair_wait::{wait_pair, PairWait};
use mdns_sd::{Receiver as MdnsReceiver, ServiceDaemon, ServiceEvent};
use parse::{parse_apps_csv, parse_conf, status_is_ok, ConfHost};
use std::collections::{BTreeMap, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// GameStream service announced by Sunshine and GeForce Experience.
pub const SERVICE_TYPE: &str = "_nvstream._tcp.local.";
/// Port of the GameStream HTTP server (`serverinfo`).
pub const SERVER_PORT: u16 = 47989;
const ONLINE_TIMEOUT: Duration = Duration::from_millis(800);
/// Hosts are re-read this often while Luna is idle in the queue.
const REFRESH_EVERY: Duration = Duration::from_secs(10);
/// Output of the Moonlight processes (pair, stream) goes here, appended.
const MOONLIGHT_LOG: &str = "/tmp/moonlight.log";

/// From `[config]`: the Moonlight command, the `Moonlight.conf` path (`None` without HOME) and how long a pairing
/// may run (`pair_timeout_s`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub bin: String,
    pub conf: Option<PathBuf>,
    pub pair_timeout: Duration,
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
                let result = list_apps(&settings.bin, &address);
                out.send(Event::Apps { address, result }).is_ok()
            }
            Ok(Request::Pair { address }) => match pair(&settings, &address, &out, &jobs, &mut waiting) {
                // The hosts are read again so the card shows the new state.
                Ok(PairEnd::Ended) => refresh.run(&out),
                Ok(PairEnd::Cancelled) => true,
                Err(()) => false,
            },
            Ok(Request::Stream { address, app }) => {
                let started = stream(&settings.bin, &address, &app);
                out.send(Event::StreamEnded { started }).is_ok()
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

/// `moonlight list <address> --csv`. Exit 255 means not paired or unreachable.
fn list_apps(bin: &str, address: &str) -> Result<Vec<App>, AppsError> {
    if address.starts_with('-') {
        return Err(AppsError::Failed); // never let an address be read as an option
    }
    match Command::new(bin).args(["list", address, "--csv"]).output() {
        Err(e) => {
            eprintln!("luna: moonlight {bin}: {e}");
            Err(AppsError::Failed)
        }
        Ok(out) if out.status.code() == Some(255) => Err(AppsError::Unreachable),
        Ok(out) if !out.status.success() => Err(AppsError::Failed),
        Ok(out) => Ok(parse_apps_csv(&String::from_utf8_lossy(&out.stdout))),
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


/// Runs `moonlight stream <host> "<app>"` and waits for it. Returns `false` only when the process could not be
/// started; the exit code is not used.
fn stream(bin: &str, address: &str, app: &str) -> bool {
    if address.starts_with('-') || app.starts_with('-') {
        return false; // never let a value be read as an option
    }
    match Command::new(bin)
        .args(stream_args(address, app))
        .stdin(Stdio::null())
        .stdout(moonlight_log())
        .stderr(moonlight_log())
        .status()
    {
        Ok(_) => true,
        Err(e) => {
            eprintln!("luna: moonlight {bin}: {e}");
            false
        }
    }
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
mod tests {
    use super::*;

    #[test]
    fn unreachable_or_bad_addresses_are_offline() {
        assert!(!serverinfo_ok(""));
        assert!(!serverinfo_ok("-x"));
        assert!(!serverinfo_ok("127.0.0.1:1x"), "a broken address does not panic");
    }

    #[test]
    fn list_of_a_missing_binary_is_a_failure() {
        assert_eq!(list_apps("/nonexistent/moonlight", "10.0.0.1"), Err(AppsError::Failed));
    }

    #[test]
    fn pair_and_stream_arguments_are_fixed_positions() {
        assert_eq!(pair_args("10.0.0.1", "0421"), ["pair", "10.0.0.1", "--pin", "0421"]);
        assert_eq!(stream_args("10.0.0.1", "Steam, Big Picture"), ["stream", "10.0.0.1", "Steam, Big Picture"]);
    }

    #[test]
    fn pin_has_four_digits() {
        for _ in 0..50 {
            let pin = make_pin();
            assert_eq!(pin.len(), 4, "{pin}");
            assert!(pin.bytes().all(|b| b.is_ascii_digit()), "{pin}");
        }
    }

    #[test]
    fn a_stream_that_cannot_start_reports_it() {
        assert!(!stream("/nonexistent/moonlight", "10.0.0.1", "Desktop"));
        assert!(!stream("/bin/true", "10.0.0.1", "-x"), "an app that looks like an option is refused");
        assert!(stream("/bin/true", "10.0.0.1", "Desktop"));
    }

    #[test]
    fn paired_only_with_a_srvcert_in_the_conf() {
        let dir = std::env::temp_dir().join(format!("luna-pair-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let conf = dir.join("Moonlight.conf");
        fs::write(&conf, "[hosts]\n1\\hostname=A\n1\\localaddress=10.0.0.4\n1\\srvcert=x\n2\\hostname=B\n2\\localaddress=10.0.0.5\n")
            .unwrap();
        assert!(is_paired(Some(&conf), "10.0.0.4"));
        assert!(!is_paired(Some(&conf), "10.0.0.5"));
        assert!(!is_paired(Some(&conf), "10.0.0.6"));
        assert!(!is_paired(None, "10.0.0.4"));
        let _ = fs::remove_dir_all(&dir);
    }

    /// `wait_pair` on real children: cancel and timeout kill the child (and keep the other requests in order), and a
    /// child that exits in time is left alone.
    #[test]
    fn pair_child_is_killed_on_cancel_or_timeout_only() {
        let sleep = || Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let (tx, rx) = mpsc::channel();
        tx.send(Request::RefreshHosts).unwrap();
        tx.send(Request::CancelPair).unwrap();
        let (mut child, mut waiting) = (sleep(), VecDeque::new());
        assert_eq!(wait_pair(&mut child, &rx, &mut waiting, Duration::from_secs(30)), PairWait::Cancelled);
        assert!(child.try_wait().unwrap().is_some());
        assert_eq!(waiting, VecDeque::from([Request::RefreshHosts]));
        let (_keep, quiet) = mpsc::channel::<Request>();
        let mut child = sleep();
        assert_eq!(wait_pair(&mut child, &quiet, &mut VecDeque::new(), Duration::from_millis(300)), PairWait::TimedOut);
        assert!(child.try_wait().unwrap().is_some());
        let mut child = Command::new("/bin/true").spawn().unwrap();
        assert_eq!(wait_pair(&mut child, &quiet, &mut VecDeque::new(), Duration::from_secs(30)), PairWait::Exited);
    }
}
