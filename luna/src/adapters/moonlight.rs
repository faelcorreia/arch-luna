//! Owner of Moonlight: hosts from `Moonlight.conf`, mDNS discovery, online check (`serverinfo`) and
//! `moonlight list` for the apps. One thread runs the jobs in order, so only one `moonlight` process
//! runs at a time (the queue). Replies are `Event`s; the core applies them.

use crate::core::{App, AppsError, Event, Host, Request};
use mdns_sd::{Receiver as MdnsReceiver, ServiceDaemon, ServiceEvent};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

/// GameStream service announced by Sunshine and GeForce Experience.
pub const SERVICE_TYPE: &str = "_nvstream._tcp.local.";
/// Port of the GameStream HTTP server (`serverinfo`).
pub const SERVER_PORT: u16 = 47989;
const ONLINE_TIMEOUT: Duration = Duration::from_millis(800);
/// Hosts are re-read this often while Luna is idle in the queue.
const REFRESH_EVERY: Duration = Duration::from_secs(10);

/// From `[config]`: the Moonlight command and the `Moonlight.conf` path (`None` without HOME).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub bin: String,
    pub conf: Option<PathBuf>,
}

/// A host as written in `Moonlight.conf`. `paired` is `srvcert` present (QSettings array `hosts`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfHost {
    pub name: String,
    pub address: String,
    pub paired: bool,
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
    loop {
        match jobs.recv_timeout(REFRESH_EVERY) {
            Ok(Request::RefreshHosts) | Err(RecvTimeoutError::Timeout) => refresh.run(&out),
            Ok(Request::ListApps { address }) => {
                let result = list_apps(&settings.bin, &address);
                if out.send(Event::Apps { address, result }).is_err() {
                    return;
                }
            }
            // Other requests belong to other owners.
            Ok(_) => {}
            Err(RecvTimeoutError::Disconnected) => return,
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
    fn run(&mut self, out: &Sender<Event>) {
        self.drain_discovery();
        let conf_hosts = match self.settings.conf.as_deref() {
            Some(path) => read_conf(path),
            None => Vec::new(),
        };
        let mut hosts: Vec<Host> = conf_hosts
            .into_iter()
            .map(|c| Host { online: serverinfo_ok(&c.address), name: c.name, address: c.address, paired: c.paired })
            .collect();
        for (address, name) in &self.found {
            if hosts.iter().any(|h| &h.address == address) {
                continue;
            }
            hosts.push(Host {
                name: name.clone(),
                address: address.clone(),
                paired: false,
                online: serverinfo_ok(address),
            });
        }
        let _ = out.send(Event::Hosts(hosts));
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

/// Parses the QSettings (INI) hosts of `Moonlight.conf`. Keys are `hosts\<n>\<field>`, written either
/// under a `[hosts]` section or as a full key in the root group. Fields used: `hostname`,
/// `localaddress`, `manualaddress`, `remoteaddress` (first non-empty wins) and `srvcert`.
pub fn parse_conf(text: &str) -> Vec<ConfHost> {
    #[derive(Default)]
    struct Partial {
        name: String,
        local: String,
        manual: String,
        remote: String,
        paired: bool,
    }
    let mut section = String::new();
    let mut hosts: BTreeMap<u32, Partial> = BTreeMap::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.to_string();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let full = if section.is_empty() { key.trim().to_string() } else { format!("{section}\\{}", key.trim()) };
        let Some(rest) = full.strip_prefix("hosts\\") else { continue };
        let Some((index, field)) = rest.split_once('\\') else { continue };
        let Ok(index) = index.parse::<u32>() else { continue };
        let entry = hosts.entry(index).or_default();
        let value = value.trim();
        match field {
            "hostname" => entry.name = value.to_string(),
            "localaddress" => entry.local = value.to_string(),
            "manualaddress" => entry.manual = value.to_string(),
            "remoteaddress" => entry.remote = value.to_string(),
            "srvcert" => entry.paired = !value.is_empty(),
            _ => {}
        }
    }
    hosts
        .into_values()
        .filter_map(|h| {
            let address = [h.local, h.manual, h.remote].into_iter().find(|a| !a.is_empty()).unwrap_or_default();
            let name = if h.name.is_empty() { address.clone() } else { h.name };
            if name.is_empty() {
                return None;
            }
            Some(ConfHost { name, address, paired: h.paired })
        })
        .collect()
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

/// True for an HTTP/1.x status line with code 200.
pub fn status_is_ok(head: &[u8]) -> bool {
    head.starts_with(b"HTTP/1.") && head.split(|b| *b == b' ').nth(1) == Some(b"200".as_slice())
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

/// Rows `name,id,...`; rows whose second field is not a number (a header) are skipped.
pub fn parse_apps_csv(text: &str) -> Vec<App> {
    text.lines()
        .filter_map(|line| {
            let fields = split_csv_line(line.trim_end_matches('\r'));
            if fields.len() < 2 {
                return None;
            }
            let id = fields[1].trim().parse::<u32>().ok()?;
            let name = fields[0].trim().to_string();
            if name.is_empty() {
                return None;
            }
            Some(App { id, name })
        })
        .collect()
}

/// One CSV line: commas split fields, `"..."` quotes a field, and `""` inside quotes is one quote.
pub fn split_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (quoted, c) {
            (true, '"') => {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cur.push('"');
                } else {
                    quoted = false;
                }
            }
            (true, c) => cur.push(c),
            (false, '"') => quoted = true,
            (false, ',') => fields.push(std::mem::take(&mut cur)),
            (false, c) => cur.push(c),
        }
    }
    fields.push(cur);
    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONF: &str = "\
[General]
version=1

[hosts]
size=3
1\\hostname=Gaming PC
1\\localaddress=192.168.1.20
1\\uuid=abc
1\\srvcert=@ByteArray(\\x30\\x82)
2\\hostname=Office
2\\remoteaddress=example.invalid
3\\hostname=Old box
3\\localaddress=192.168.1.30
3\\srvcert=
";

    #[test]
    fn conf_hosts_keep_order_address_and_paired_flag() {
        let hosts = parse_conf(CONF);
        assert_eq!(hosts.len(), 3);
        assert_eq!(hosts[0], ConfHost { name: "Gaming PC".into(), address: "192.168.1.20".into(), paired: true });
        assert_eq!(hosts[1].address, "example.invalid", "remote address is the fallback");
        assert!(!hosts[1].paired, "no srvcert means not paired");
        assert!(!hosts[2].paired, "an empty srvcert means not paired");
    }

    #[test]
    fn conf_accepts_keys_in_the_root_group() {
        let text = "hosts\\size=1\nhosts\\1\\hostname=Root\nhosts\\1\\localaddress=10.0.0.5\nhosts\\1\\srvcert=x\n";
        assert_eq!(parse_conf(text), vec![ConfHost { name: "Root".into(), address: "10.0.0.5".into(), paired: true }]);
    }

    #[test]
    fn conf_without_hosts_is_empty() {
        assert!(parse_conf("[General]\nversion=1\n").is_empty());
        assert!(parse_conf("").is_empty());
    }

    #[test]
    fn csv_handles_quotes_and_escaped_quotes() {
        assert_eq!(split_csv_line("Desktop,1"), vec!["Desktop", "1"]);
        assert_eq!(split_csv_line("\"Steam, Big Picture\",2"), vec!["Steam, Big Picture", "2"]);
        assert_eq!(split_csv_line("\"Doom \"\"Eternal\"\"\",3"), vec!["Doom \"Eternal\"", "3"]);
        assert_eq!(split_csv_line("a,,b"), vec!["a", "", "b"]);
    }

    #[test]
    fn apps_csv_skips_headers_and_blank_lines() {
        let text = "Name,ID\r\nDesktop,1\r\n\r\n\"Steam, Big Picture\",2\n";
        let apps = parse_apps_csv(text);
        assert_eq!(apps.len(), 2);
        assert_eq!((apps[0].name.as_str(), apps[0].id), ("Desktop", 1));
        assert_eq!((apps[1].name.as_str(), apps[1].id), ("Steam, Big Picture", 2));
    }

    #[test]
    fn serverinfo_status_line() {
        assert!(status_is_ok(b"HTTP/1.1 200 OK\r\n"));
        assert!(!status_is_ok(b"HTTP/1.1 404 Not Found\r\n"));
        assert!(!status_is_ok(b""));
        assert!(!status_is_ok(b"SSH-2.0-OpenSSH"));
    }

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
}
