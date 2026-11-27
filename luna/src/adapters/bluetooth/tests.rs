//! Owner loop with a fake `Bluez` (no D-Bus): the first read, the reconnection, the requests, the search and its
//! stop, the results of a pairing (ConfigDirty only on success), and the connect transitions between reads.

use super::{serve, transitions, Answers, Bluez, Ctx, Settings, Worker};
use crate::core::{BtDevice, BtOp, BtSnapshot, DeviceKind, Event, Request};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// The fake's state, shared by the loop and its jobs (each job makes its own handle).
#[derive(Default)]
struct World {
    devices: Vec<BtDevice>,
    log: Vec<String>,
    /// Which addresses pair successfully.
    pairable: Vec<String>,
    discovering: bool,
    adapter: bool,
}

#[derive(Clone)]
struct FakeBt(Arc<Mutex<World>>);

fn device(address: &str, paired: bool, connected: bool) -> BtDevice {
    BtDevice {
        address: address.into(),
        name: format!("dev {address}"),
        kind: DeviceKind::Controller,
        paired,
        trusted: paired,
        connected,
        battery: None,
        rssi: None,
    }
}

impl Bluez for FakeBt {
    fn restart(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn snapshot(&mut self) -> Result<BtSnapshot, String> {
        let w = self.0.lock().unwrap();
        if !w.adapter {
            return Ok(BtSnapshot::default());
        }
        Ok(BtSnapshot { adapter: true, powered: true, discovering: w.discovering, devices: w.devices.clone() })
    }
    fn set_discovery(&mut self, on: bool) -> Result<(), String> {
        self.0.lock().unwrap().discovering = on;
        Ok(())
    }
    fn connect(&mut self, address: &str) -> Result<(), String> {
        let mut w = self.0.lock().unwrap();
        if !w.adapter {
            return Err("no adapter".into());
        }
        w.log.push(format!("connect {address}"));
        if let Some(d) = w.devices.iter_mut().find(|d| d.address == address) {
            d.connected = true;
        }
        Ok(())
    }
    fn disconnect(&mut self, address: &str) -> Result<(), String> {
        let mut w = self.0.lock().unwrap();
        w.log.push(format!("disconnect {address}"));
        if let Some(d) = w.devices.iter_mut().find(|d| d.address == address) {
            d.connected = false;
        }
        Ok(())
    }
    fn pair(&mut self, address: &str) -> Result<(), String> {
        let mut w = self.0.lock().unwrap();
        w.log.push(format!("pair {address}"));
        if w.pairable.iter().any(|a| a == address) {
            Ok(())
        } else {
            Err("pairing failed".into())
        }
    }
    fn forget(&mut self, address: &str) -> Result<(), String> {
        self.0.lock().unwrap().log.push(format!("forget {address}"));
        Ok(())
    }
    fn cancel_pair(&mut self, address: &str) -> Result<(), String> {
        self.0.lock().unwrap().log.push(format!("cancel {address}"));
        Ok(())
    }
}

fn settings() -> Settings {
    Settings { pair_timeout: Duration::from_secs(5), connect_timeout: Duration::from_secs(5), scan_for: Duration::from_millis(300) }
}

fn ctx(world: Arc<Mutex<World>>) -> Ctx {
    let worker: Worker = Arc::new(move |_| Box::new(FakeBt(world.clone())));
    Ctx::new(settings(), worker, Arc::new(Answers::new()))
}

/// Runs the loop with `jobs` (sent before it starts), then waits for the jobs (their senders close) and returns
/// every event in order. The request sender is dropped after `hold`, which ends the loop: a search runs for its
/// time before that, and the test never waits on the loop itself.
fn run_hold(world: Arc<Mutex<World>>, jobs: Vec<Request>, hold: Duration) -> Vec<Event> {
    let (req_tx, req_rx) = mpsc::channel();
    let (ev_tx, ev_rx) = mpsc::channel();
    for job in jobs {
        req_tx.send(job).unwrap();
    }
    let closer = thread::spawn(move || {
        thread::sleep(hold);
        drop(req_tx);
    });
    let ctx = ctx(world.clone());
    let mut bt = FakeBt(world);
    serve(&ctx, &mut bt, &req_rx, &ev_tx);
    drop(ev_tx);
    closer.join().unwrap();
    ev_rx.iter().collect()
}

fn run(world: Arc<Mutex<World>>, jobs: Vec<Request>) -> Vec<Event> {
    run_hold(world, jobs, Duration::ZERO)
}

fn read_of(events: &[Event]) -> Vec<&BtSnapshot> {
    events.iter().filter_map(|e| if let Event::Bluetooth(s) = e { Some(s) } else { None }).collect()
}

fn world(devices: Vec<BtDevice>) -> Arc<Mutex<World>> {
    Arc::new(Mutex::new(World { devices, adapter: true, ..World::default() }))
}

#[test]
fn the_first_read_is_sent_at_once_and_has_no_transitions() {
    let events = run(world(vec![device("A", true, true)]), vec![Request::BtRefresh]);
    assert!(matches!(events.first(), Some(Event::Bluetooth(s)) if s.devices.len() == 1));
    assert!(!events.iter().any(|e| matches!(e, Event::BtConnection { .. })), "what was connected before Luna is not news");
}

#[test]
fn paired_and_trusted_devices_that_are_not_connected_are_connected_at_start() {
    let w = world(vec![device("A", true, false), device("B", false, false)]);
    run(w.clone(), vec![]);
    let log = w.lock().unwrap().log.clone();
    assert_eq!(log, vec!["connect A".to_string()], "only the paired one, and only once");
}

#[test]
fn a_successful_pairing_is_ok_then_config_dirty_then_a_read() {
    let w = world(vec![device("A", false, false)]);
    w.lock().unwrap().pairable.push("A".into());
    let events = run(w, vec![Request::BtPair { address: "A".into() }]);
    let pos = |pred: &dyn Fn(&Event) -> bool| events.iter().position(|e| pred(e)).expect("event");
    let result = pos(&|e| matches!(e, Event::BtOpResult { op: BtOp::Pair, ok: true, .. }));
    let dirty = pos(&|e| matches!(e, Event::ConfigDirty));
    assert!(result < dirty, "the result comes before ConfigDirty");
    assert!(events.iter().skip(dirty).any(|e| matches!(e, Event::Bluetooth(_))), "a read follows");
}

#[test]
fn a_failed_pairing_reports_the_failure_and_no_config_dirty() {
    let events = run(world(vec![device("A", false, false)]), vec![Request::BtPair { address: "A".into() }]);
    assert!(events.iter().any(|e| matches!(e, Event::BtOpResult { op: BtOp::Pair, ok: false, .. })));
    assert!(!events.iter().any(|e| matches!(e, Event::ConfigDirty)));
}

#[test]
fn connect_then_disconnect_send_the_transitions_between_reads() {
    let w = world(vec![device("A", true, false)]);
    let events = run(w, vec![Request::BtConnect { address: "A".into() }]);
    let transitions: Vec<bool> = events
        .iter()
        .filter_map(|e| if let Event::BtConnection { connected, .. } = e { Some(*connected) } else { None })
        .collect();
    assert_eq!(transitions, vec![true], "one transition, to connected");
    let w = world(vec![device("A", true, true)]);
    // A read before the disconnect, so the job's read sees the change.
    let events = run(w, vec![Request::BtRefresh, Request::BtDisconnect { address: "A".into() }]);
    assert!(events.iter().any(|e| matches!(e, Event::BtConnection { connected: false, .. })));
}

#[test]
fn a_search_is_stopped_by_the_owner_after_its_time() {
    let w = world(vec![]);
    let events = run_hold(w.clone(), vec![Request::BtScan(true)], Duration::from_secs(2));
    assert!(read_of(&events).iter().any(|s| s.discovering), "the search shows as running");
    assert!(!w.lock().unwrap().discovering, "the search stopped after scan_for, without a request");
}

#[test]
fn without_an_adapter_only_the_quiet_read_is_sent() {
    let w = Arc::new(Mutex::new(World { adapter: false, ..World::default() }));
    let events = run(w, vec![Request::BtRefresh, Request::BtConnect { address: "A".into() }]);
    assert!(events.iter().all(|e| matches!(e, Event::Bluetooth(s) if !s.adapter) || matches!(e, Event::BtOpResult { ok: false, .. })));
}

#[test]
fn transitions_are_the_connected_changes_and_a_vanished_connected_device() {
    let before = BtSnapshot { adapter: true, powered: true, discovering: false, devices: vec![device("A", true, true), device("B", true, false)] };
    let after = BtSnapshot { adapter: true, powered: true, discovering: false, devices: vec![device("A", true, false), device("B", true, true), device("C", true, true)] };
    let events = transitions(Some(&before), &after);
    assert_eq!(events.len(), 3, "A disconnected, B connected, C is new and connected");
    assert!(transitions(None, &after).is_empty(), "the first read has no transitions");
    let gone = BtSnapshot { adapter: true, powered: true, discovering: false, devices: vec![] };
    let events = transitions(Some(&after), &gone);
    assert!(events.iter().any(|e| matches!(e, Event::BtConnection { connected: false, .. })), "a vanished device counted as disconnected");
}
