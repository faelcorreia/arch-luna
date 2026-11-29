//! The network and log facts of a report (item 41): `ip -br addr` and `ip route` (through `timed`), the hosts of
//! `Moonlight.conf` with a TCP probe of 47989 and 47984 and a `GET /serverinfo` on 47989 (the HTTP code and the time),
//! and the tail of the Moonlight and Luna logs. Probes use `std::net` with short limits. Only addresses and names are
//! read from the conf: no password, PIN or certificate. The text is `report.rs`'s job.

use crate::adapters::moonlight::{parse::parse_conf, MOONLIGHT_LOG, SERVER_PORT};
use super::redact::scrub;
use crate::adapters::timed::{self, RunError};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::time::{Duration, Instant};

/// Where Luna's own output goes (`iso/build.sh`'s loop, cleared at reboot).
pub const LUNA_LOG: &str = "/tmp/luna.log";
/// The probes of a host: a connect, and the answer to `serverinfo` (a read limit each).
const PROBE_LIMIT: Duration = Duration::from_secs(1);
/// The GameStream HTTPS port, probed next to 47989.
const HTTPS_PORT: u16 = 47984;
/// The `ip` commands are quick reads.
const IP_LIMIT: Duration = Duration::from_secs(5);
/// The last lines of each log, and the most bytes read from its end.
pub const LOG_LINES: usize = 300;
const LOG_BYTES: u64 = 96 * 1024;

/// What the probes and the commands saw. Empty strings and empty lists when a source could not be read.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Facts {
    pub addresses: String,
    pub routes: String,
    pub hosts: Vec<HostProbe>,
}

/// One host of `Moonlight.conf`: the TCP answers of 47989 and 47984, and the `serverinfo` HTTP code (None: no
/// answer) with its time in milliseconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostProbe {
    pub name: String,
    pub address: String,
    pub tcp_47989: bool,
    pub tcp_47984: bool,
    pub http: Option<u16>,
    pub http_ms: u128,
}

/// Reads the facts. `conf` is `Moonlight.conf` (None or unreadable: no hosts).
pub fn read(conf: Option<&Path>) -> Facts {
    let hosts = conf
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map(|text| parse_conf(&text))
        .unwrap_or_default()
        .into_iter()
        .filter(|h| !h.address.is_empty() && !h.address.starts_with('-'))
        .map(|h| probe_host(h.name, h.address))
        .collect();
    Facts {
        addresses: command("ip", &["-br", "addr"]),
        routes: command("ip", &["route"]),
        hosts,
    }
}

/// The output of a quick command, or a line that says it did not run.
fn command(name: &str, args: &[&str]) -> String {
    match timed::output(name, args, IP_LIMIT) {
        Ok(text) => text.trim_end().to_string(),
        Err(RunError::NotFound) => format!("({name} not installed)"),
        Err(RunError::Failed(_)) => format!("({name} failed)"),
    }
}

fn probe_host(name: String, address: String) -> HostProbe {
    let tcp_47989 = tcp_ok(&address, SERVER_PORT);
    let tcp_47984 = tcp_ok(&address, HTTPS_PORT);
    let started = Instant::now();
    let http = serverinfo_code(&address);
    HostProbe { name, address, tcp_47989, tcp_47984, http, http_ms: started.elapsed().as_millis() }
}

/// A TCP connect within the limit. Any resolution failure is "no".
fn tcp_ok(address: &str, port: u16) -> bool {
    let Some(target) = format!("{address}:{port}").to_socket_addrs().ok().and_then(|mut a| a.next()) else {
        return false;
    };
    TcpStream::connect_timeout(&target, PROBE_LIMIT).is_ok()
}

/// `GET /serverinfo` on 47989: the status code of the first line, None when there is no answer in time.
fn serverinfo_code(address: &str) -> Option<u16> {
    let target = format!("{address}:{SERVER_PORT}").to_socket_addrs().ok()?.next()?;
    let mut stream = TcpStream::connect_timeout(&target, PROBE_LIMIT).ok()?;
    stream.set_read_timeout(Some(PROBE_LIMIT)).ok()?;
    stream.set_write_timeout(Some(PROBE_LIMIT)).ok()?;
    let request = format!("GET /serverinfo HTTP/1.0\r\nHost: {address}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).ok()?;
    let mut head = [0u8; 64];
    let n = stream.read(&mut head).unwrap_or(0);
    let line = std::str::from_utf8(&head[..n]).ok()?.lines().next()?;
    line.split_whitespace().nth(1)?.parse().ok()
}

/// The last `LOG_LINES` lines of a log, read from at most its last `LOG_BYTES`, without the lines that carry a secret
/// (`redact::scrub`, item 62; the report and the support log both take their tails from here). A missing file says so.
pub fn log_tail(path: &str) -> String {
    let Ok(mut file) = File::open(path) else {
        return format!("({path} not found)");
    };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let from = len.saturating_sub(LOG_BYTES);
    let mut bytes = Vec::new();
    if file.seek(SeekFrom::Start(from)).is_err() || file.read_to_end(&mut bytes).is_err() {
        return format!("({path} could not be read)");
    }
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    scrub(&lines[lines.len().saturating_sub(LOG_LINES)..].join("\n"))
}

/// The two logs of a report, with their names: Moonlight's (`adapters/moonlight.rs`) and Luna's.
pub fn logs() -> [(&'static str, String); 2] {
    [(MOONLIGHT_LOG, log_tail(MOONLIGHT_LOG)), (LUNA_LOG, log_tail(LUNA_LOG))]
}
