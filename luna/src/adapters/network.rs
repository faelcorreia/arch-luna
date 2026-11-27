//! Network owner: NetworkManager (`org.freedesktop.NetworkManager`) over D-Bus. Answers the core's requests with a
//! fresh read (`Event::Network`), connects and forgets Wi-Fi networks, and reports `BootNetworkTimeout` when no
//! link came up in time after boot. A signal from NetworkManager only wakes the owner (`RefreshNetwork`); the state
//! comes from the read. The D-Bus calls are in `network/nm.rs`; this file talks to them through the `Nm` trait, so
//! the loop is tested with a fake (`network/tests.rs`). A test fake of NetworkManager is in `network/fake.rs`.

mod details;
mod ip;
mod nm;
mod saved;
mod proxies;
#[cfg(test)]
mod fake;
#[cfg(test)]
mod dbus_tests;
#[cfg(test)]
mod tests;

use crate::core::{Event, IpConfig, NetSnapshot, Request, Secret};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

/// How long a connect may take (NetworkManager, DHCP and the WPA handshake) before it is given up.
pub const CONNECT_WAIT: Duration = Duration::from_secs(45);
/// How long the loop sleeps when nothing is due; a request wakes it at once.
const IDLE: Duration = Duration::from_secs(3600);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Time after boot without a link before `BootNetworkTimeout` (`network_timeout_s`). Zero turns it off.
    pub boot_wait: Duration,
}

/// What the owner asks NetworkManager for. An error is text for the log; it never carries a password.
pub trait Nm {
    /// The connectivity, the Wi-Fi list and the network in use.
    fn snapshot(&mut self) -> Result<NetSnapshot, String>;
    fn scan(&mut self) -> Result<(), String>;
    /// Connects and waits up to `wait` for the link. `Ok(false)` when it did not come up (the profile made for it is
    /// removed). `password` None is an open network, or the saved profile of that SSID.
    fn connect(&mut self, ssid: &str, password: Option<&Secret>, hidden: bool, wait: Duration) -> Result<bool, String>;
    fn forget(&mut self, ssid: &str) -> Result<(), String>;
    /// Sets the IPv4 of the connection in use and activates it again. `Ok(false)` when it is not active again in time.
    fn apply_ip(&mut self, config: &IpConfig, wait: Duration) -> Result<bool, String>;
    /// Makes NetworkManager read its profiles again (after the vault restored them).
    fn reload_connections(&mut self) -> Result<(), String>;
}

/// Starts the owner thread. The receiver gets `Event`s; requests (and the signal wake-ups from NetworkManager) go
/// to the returned sender. Without a system bus the owner runs and reports no link and no Wi-Fi adapter.
pub fn spawn(settings: Settings) -> (Sender<Request>, Receiver<Event>) {
    let (req_tx, req_rx) = mpsc::channel();
    let (ev_tx, ev_rx) = mpsc::channel();
    let wake = req_tx.clone();
    let spawned = thread::Builder::new().name("luna-network".into()).spawn(move || {
        let mut nm: Box<dyn Nm> = match nm::Dbus::system(wake) {
            Ok(dbus) => Box::new(dbus),
            Err(e) => {
                eprintln!("luna: network: {e}");
                Box::new(Unavailable)
            }
        };
        serve(&settings, nm.as_mut(), &req_rx, &ev_tx);
    });
    if let Err(e) = spawned {
        eprintln!("luna: network thread: {e}");
    }
    (req_tx, ev_rx)
}

/// Runs until the requests are closed. Sends the first read at once, then answers each request.
pub fn serve(settings: &Settings, nm: &mut dyn Nm, jobs: &Receiver<Request>, out: &Sender<Event>) {
    let mut online = false;
    let mut boot = (!settings.boot_wait.is_zero()).then(|| Instant::now() + settings.boot_wait);
    if !read(nm, out, &mut online) {
        return;
    }
    loop {
        if let Some(due) = boot {
            if online || Instant::now() >= due {
                boot = None;
                if !online && out.send(Event::BootNetworkTimeout).is_err() {
                    return;
                }
            }
        }
        let wait = boot.map_or(IDLE, |due| due.saturating_duration_since(Instant::now()));
        match jobs.recv_timeout(wait) {
            Ok(req) => {
                if !handle(req, nm, out, &mut online) {
                    return;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Answers one request. False when the core is gone. Requests of other owners are ignored.
fn handle(req: Request, nm: &mut dyn Nm, out: &Sender<Event>, online: &mut bool) -> bool {
    match req {
        Request::RefreshNetwork => read(nm, out, online),
        Request::NetReloadConnections => {
            if let Err(e) = nm.reload_connections() {
                eprintln!("luna: network reload: {e}");
            }
            read(nm, out, online)
        }
        Request::WifiScan => {
            if let Err(e) = nm.scan() {
                eprintln!("luna: wifi scan: {e}");
            }
            read(nm, out, online)
        }
        Request::WifiConnect { ssid, password, hidden } => {
            let connected = nm.connect(&ssid, password.as_ref(), hidden, CONNECT_WAIT).unwrap_or_else(|e| {
                eprintln!("luna: wifi connect: {e}");
                false
            });
            if out.send(Event::WifiResult { ssid, connected }).is_err() {
                return false;
            }
            if connected && out.send(Event::ConfigDirty).is_err() {
                return false;
            }
            read(nm, out, online)
        }
        Request::WifiForget { ssid } => {
            if let Err(e) = nm.forget(&ssid) {
                eprintln!("luna: wifi forget: {e}");
            }
            read(nm, out, online)
        }
        Request::NetApply(config) => {
            let ok = nm.apply_ip(&config, CONNECT_WAIT).unwrap_or_else(|e| {
                eprintln!("luna: network apply: {e}");
                false
            });
            if out.send(Event::NetApplied { ok }).is_err() {
                return false;
            }
            if ok && out.send(Event::ConfigDirty).is_err() {
                return false;
            }
            read(nm, out, online)
        }
        _ => true,
    }
}

/// Reads the network and sends it. Remembers whether there is a link (for the boot check).
fn read(nm: &mut dyn Nm, out: &Sender<Event>, online: &mut bool) -> bool {
    let snapshot = nm.snapshot().unwrap_or_else(|e| {
        eprintln!("luna: network read: {e}");
        NetSnapshot::default()
    });
    *online = snapshot.connectivity.online();
    out.send(Event::Network(snapshot)).is_ok()
}

/// Without NetworkManager on the bus: no link, no Wi-Fi adapter, and every change fails.
struct Unavailable;

impl Nm for Unavailable {
    fn snapshot(&mut self) -> Result<NetSnapshot, String> {
        Ok(NetSnapshot::default())
    }
    fn scan(&mut self) -> Result<(), String> {
        Err("NetworkManager is not available".into())
    }
    fn connect(&mut self, _: &str, _: Option<&Secret>, _: bool, _: Duration) -> Result<bool, String> {
        Err("NetworkManager is not available".into())
    }
    fn forget(&mut self, _: &str) -> Result<(), String> {
        Err("NetworkManager is not available".into())
    }
    fn apply_ip(&mut self, _: &IpConfig, _: Duration) -> Result<bool, String> {
        Err("NetworkManager is not available".into())
    }
    fn reload_connections(&mut self) -> Result<(), String> {
        Err("NetworkManager is not available".into())
    }
}
