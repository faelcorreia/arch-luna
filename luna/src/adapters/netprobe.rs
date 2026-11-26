//! Network probes of the connection test on the Network screen (owner): does the gateway answer, does the name
//! resolve, does the PC accept a TCP connection on the Moonlight port. TCP connects only: ICMP needs privilege, so
//! there is no ping. The gateway is tried on port 80, then 53; "connection refused" means the host answered, so it is
//! reachable, and a timeout on both ports is unreachable. Every probe has its own time bound, and the answer is one
//! `Event::NetProbes`. Tests (`netprobe/tests.rs`) use a fake `Reach` and 127.0.0.1 listeners, never the real network.

use crate::core::{Event, Outcome, Reason, Request};
use std::io::{self, ErrorKind};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(test)]
mod tests;

/// Moonlight's port on the PC (the PC is reachable when it accepts a connection here).
pub const MOONLIGHT_PORT: u16 = 47989;
/// The name the DNS line resolves.
pub const DNS_NAME: &str = "archlinux.org";
/// Gateway ports, in the order they are tried (HTTP, then DNS).
const GATEWAY_PORTS: [u16; 2] = [80, 53];
const CONNECT_WAIT: Duration = Duration::from_secs(2);
const RESOLVE_WAIT: Duration = Duration::from_secs(5);

/// The network as the probes need it. `System` is the real one; the tests pass a fake.
pub trait Reach {
    /// Opens a TCP connection to `addr` within `wait`. Ok when it is accepted.
    fn connect(&self, addr: SocketAddr, wait: Duration) -> io::Result<()>;
    /// Resolves `host:port` (a name or an address) within `RESOLVE_WAIT`.
    fn resolve(&self, host: &str, port: u16) -> io::Result<Vec<SocketAddr>>;
}

/// The real network: `TcpStream::connect_timeout`, and the system resolver on its own thread, so the wait can end
/// (a resolver call that hangs is left behind when the wait ends; it returns on its own).
pub struct System;

impl Reach for System {
    fn connect(&self, addr: SocketAddr, wait: Duration) -> io::Result<()> {
        TcpStream::connect_timeout(&addr, wait).map(drop)
    }

    fn resolve(&self, host: &str, port: u16) -> io::Result<Vec<SocketAddr>> {
        let (tx, rx) = mpsc::channel();
        let (host, port) = (host.to_string(), port);
        thread::spawn(move || {
            let _ = tx.send((host.as_str(), port).to_socket_addrs().map(|i| i.collect::<Vec<_>>()));
        });
        rx.recv_timeout(RESOLVE_WAIT).map_err(|_| io::Error::new(ErrorKind::TimedOut, "resolver timeout"))?
    }
}

/// The gateway: port 80, then 53. Any answer, or "connection refused", is reachable.
pub fn gateway_outcome(reach: &dyn Reach, gateway: Option<Ipv4Addr>) -> Outcome {
    let Some(gateway) = gateway else { return Outcome::Skipped };
    let mut timed_out = false;
    for port in GATEWAY_PORTS {
        match reach.connect(SocketAddr::new(IpAddr::V4(gateway), port), CONNECT_WAIT) {
            Ok(()) => return Outcome::Ok { ms: None },
            Err(e) if e.kind() == ErrorKind::ConnectionRefused => return Outcome::Ok { ms: None },
            Err(e) => timed_out |= is_timeout(&e),
        }
    }
    Outcome::Failed(if timed_out { Reason::Timeout } else { Reason::Unreachable })
}

/// The DNS: a name resolves, within the wait.
pub fn dns_outcome(reach: &dyn Reach) -> Outcome {
    match reach.resolve(DNS_NAME, 443) {
        Ok(addrs) if !addrs.is_empty() => Outcome::Ok { ms: None },
        Ok(_) => Outcome::Failed(Reason::NotResolved),
        Err(e) if is_timeout(&e) => Outcome::Failed(Reason::Timeout),
        Err(_) => Outcome::Failed(Reason::NotResolved),
    }
}

/// The PC: a TCP connection on `port` is accepted; the latency is the time it took. A refused connection means the
/// PC answered but nothing listens there (Moonlight's host is not running).
pub fn host_outcome(reach: &dyn Reach, host: Option<&str>, port: u16) -> Outcome {
    let Some(host) = host else { return Outcome::Skipped };
    let addr = match reach.resolve(host, port) {
        Ok(addrs) => match addrs.first() {
            Some(addr) => *addr,
            None => return Outcome::Failed(Reason::NotResolved),
        },
        Err(_) => return Outcome::Failed(Reason::NotResolved),
    };
    let started = Instant::now();
    match reach.connect(addr, CONNECT_WAIT) {
        Ok(()) => Outcome::Ok { ms: Some(started.elapsed().as_millis().min(u128::from(u32::MAX)) as u32) },
        Err(e) if e.kind() == ErrorKind::ConnectionRefused => Outcome::Failed(Reason::Refused),
        Err(e) if is_timeout(&e) => Outcome::Failed(Reason::Timeout),
        Err(_) => Outcome::Failed(Reason::Unreachable),
    }
}

/// The three probes of the screen, against the gateway of the link and the PC known (a missing target is skipped).
pub fn run(reach: &dyn Reach, gateway: Option<Ipv4Addr>, host: Option<&str>) -> Event {
    Event::NetProbes {
        gateway: gateway_outcome(reach, gateway),
        dns: dns_outcome(reach),
        host: host_outcome(reach, host, MOONLIGHT_PORT),
    }
}

fn is_timeout(e: &io::Error) -> bool {
    matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock)
}

/// Starts the probe thread. Requests `NetProbe` go in; each one is answered with `Event::NetProbes`.
pub fn spawn() -> (Sender<Request>, Receiver<Event>) {
    let (req_tx, req_rx) = mpsc::channel::<Request>();
    let (ev_tx, ev_rx) = mpsc::channel();
    let spawned = thread::Builder::new().name("luna-netprobe".into()).spawn(move || {
        for req in req_rx {
            if let Request::NetProbe { gateway, host } = req {
                if ev_tx.send(run(&System, gateway, host.as_deref())).is_err() {
                    return;
                }
            }
        }
    });
    if let Err(e) = spawned {
        eprintln!("luna: network probes: {e}");
    }
    (req_tx, ev_rx)
}
