//! Owner loop with a fake `Nm` (no D-Bus): the first read, requests, results, the boot timeout and the end of the
//! loop. The D-Bus side is tested against the fake NetworkManager in `network/fake.rs`.

use super::{serve, Nm, Settings};
use crate::core::{Connectivity, Event, IpConfig, NetSnapshot, Network, Request, Secret};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

#[derive(Default)]
struct FakeNm {
    online: bool,
    /// What `connect` answers.
    connect_ok: bool,
    /// Calls seen: ("connect", ssid, password present, hidden), ("scan"), ("forget", ssid).
    calls: Vec<String>,
}

impl Nm for FakeNm {
    fn snapshot(&mut self) -> Result<NetSnapshot, String> {
        let connectivity = if self.online { Connectivity::Limited } else { Connectivity::Offline };
        let networks = vec![Network { ssid: "Casa".into(), strength: 70, secured: true, saved: false }];
        Ok(NetSnapshot { connectivity, wifi: true, networks, connected: None, link: None })
    }
    fn scan(&mut self) -> Result<(), String> {
        self.calls.push("scan".into());
        Ok(())
    }
    fn connect(&mut self, ssid: &str, password: Option<&Secret>, hidden: bool, _: Duration) -> Result<bool, String> {
        self.calls.push(format!("connect {ssid} {} {hidden}", password.is_some()));
        if self.connect_ok {
            self.online = true;
        }
        Ok(self.connect_ok)
    }
    fn forget(&mut self, ssid: &str) -> Result<(), String> {
        self.calls.push(format!("forget {ssid}"));
        Ok(())
    }
    fn apply_ip(&mut self, config: &IpConfig, _: Duration) -> Result<bool, String> {
        self.calls.push(format!("apply {}", matches!(config, IpConfig::Auto)));
        Ok(self.connect_ok)
    }
    fn reload_connections(&mut self) -> Result<(), String> {
        self.calls.push("reload".into());
        Ok(())
    }
}

/// Runs the loop with `jobs` (sent before the start) and returns the events once it ends. The loop ends when the
/// request sender is dropped, which happens after `jobs` are sent, so the test never waits.
fn run(nm: &mut FakeNm, boot_wait: Duration, jobs: Vec<Request>) -> Vec<Event> {
    let (req_tx, req_rx): (Sender<Request>, Receiver<Request>) = mpsc::channel();
    let (ev_tx, ev_rx) = mpsc::channel();
    for job in jobs {
        req_tx.send(job).unwrap();
    }
    drop(req_tx);
    serve(&Settings { boot_wait }, nm, &req_rx, &ev_tx);
    drop(ev_tx);
    ev_rx.iter().collect()
}

#[test]
fn the_first_read_is_sent_at_start() {
    let events = run(&mut FakeNm::default(), Duration::ZERO, vec![]);
    assert!(matches!(events.as_slice(), [Event::Network(s)] if s.networks.len() == 1));
}

#[test]
fn a_refresh_and_a_scan_each_send_a_read() {
    let mut nm = FakeNm::default();
    let events = run(&mut nm, Duration::ZERO, vec![Request::RefreshNetwork, Request::WifiScan]);
    assert_eq!(events.len(), 3);
    assert_eq!(nm.calls, vec!["scan".to_string()]);
}

#[test]
fn a_successful_connect_reports_result_then_config_dirty_then_the_read() {
    let mut nm = FakeNm { connect_ok: true, ..FakeNm::default() };
    let job = Request::WifiConnect { ssid: "Casa".into(), password: Some(Secret::new("12345678")), hidden: false };
    let events = run(&mut nm, Duration::ZERO, vec![job]);
    assert_eq!(events[1], Event::WifiResult { ssid: "Casa".into(), connected: true });
    assert_eq!(events[2], Event::ConfigDirty);
    assert!(matches!(events[3], Event::Network(_)));
    assert_eq!(nm.calls, vec!["connect Casa true false".to_string()]);
}

#[test]
fn a_failed_connect_reports_failure_and_no_config_dirty() {
    let mut nm = FakeNm { connect_ok: false, ..FakeNm::default() };
    let job = Request::WifiConnect { ssid: "Casa".into(), password: Some(Secret::new("12345678")), hidden: true };
    let events = run(&mut nm, Duration::ZERO, vec![job]);
    assert_eq!(events[1], Event::WifiResult { ssid: "Casa".into(), connected: false });
    assert!(!events.contains(&Event::ConfigDirty));
    assert_eq!(nm.calls, vec!["connect Casa true true".to_string()]);
}

#[test]
fn an_open_connect_passes_no_password() {
    let mut nm = FakeNm { connect_ok: true, ..FakeNm::default() };
    run(&mut nm, Duration::ZERO, vec![Request::WifiConnect { ssid: "Cafe".into(), password: None, hidden: false }]);
    assert_eq!(nm.calls, vec!["connect Cafe false false".to_string()]);
}

#[test]
fn forget_asks_and_reads() {
    let mut nm = FakeNm::default();
    let events = run(&mut nm, Duration::ZERO, vec![Request::WifiForget { ssid: "Casa".into() }]);
    assert_eq!(nm.calls, vec!["forget Casa".to_string()]);
    assert_eq!(events.len(), 2);
}

#[test]
fn other_owners_requests_are_ignored() {
    let events = run(&mut FakeNm::default(), Duration::ZERO, vec![Request::PowerOff]);
    assert_eq!(events.len(), 1);
}

#[test]
fn no_link_after_the_boot_wait_reports_the_timeout() {
    let (req_tx, req_rx) = mpsc::channel::<Request>();
    let (ev_tx, ev_rx) = mpsc::channel();
    // The request side stays open for a while, so only the timer can end the wait. It is dropped after 2 s at most.
    let closer = thread::spawn(move || {
        thread::sleep(Duration::from_millis(400));
        drop(req_tx);
    });
    let mut nm = FakeNm::default();
    serve(&Settings { boot_wait: Duration::from_millis(100) }, &mut nm, &req_rx, &ev_tx);
    drop(ev_tx);
    closer.join().unwrap();
    let events: Vec<Event> = ev_rx.iter().collect();
    assert!(events.contains(&Event::BootNetworkTimeout));
}

#[test]
fn a_link_before_the_boot_wait_reports_no_timeout() {
    let (req_tx, req_rx) = mpsc::channel::<Request>();
    let (ev_tx, ev_rx) = mpsc::channel();
    let closer = thread::spawn(move || {
        thread::sleep(Duration::from_millis(300));
        drop(req_tx);
    });
    let mut nm = FakeNm { online: true, ..FakeNm::default() };
    serve(&Settings { boot_wait: Duration::from_millis(100) }, &mut nm, &req_rx, &ev_tx);
    drop(ev_tx);
    closer.join().unwrap();
    assert!(!ev_rx.iter().any(|e| e == Event::BootNetworkTimeout));
}

#[test]
fn an_ip_change_reports_the_result_then_config_and_a_read() {
    let mut nm = FakeNm { connect_ok: true, ..FakeNm::default() };
    let events = run(&mut nm, Duration::ZERO, vec![Request::NetApply(IpConfig::Auto)]);
    assert!(matches!(events[0], Event::Network(_)), "first read at start");
    assert_eq!(events[1], Event::NetApplied { ok: true });
    assert_eq!(events[2], Event::ConfigDirty);
    assert!(matches!(events[3], Event::Network(_)));
    assert_eq!(nm.calls, vec!["apply true".to_string()]);
}

#[test]
fn a_refused_ip_change_reports_no_config_dirty() {
    let mut nm = FakeNm { connect_ok: false, ..FakeNm::default() };
    let events = run(&mut nm, Duration::ZERO, vec![Request::NetApply(IpConfig::Auto)]);
    assert_eq!(events[1], Event::NetApplied { ok: false });
    assert!(!events.contains(&Event::ConfigDirty));
}
