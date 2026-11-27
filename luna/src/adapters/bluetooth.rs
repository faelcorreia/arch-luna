//! Bluetooth owner: BlueZ (`org.bluez`) over D-Bus. Reads the adapter and its devices (`Event::Bluetooth`), runs
//! searches (stopped after `scan_for`), and connects, disconnects, pairs and forgets devices. Pairing, connect and
//! disconnect run on their own threads with their own bus connection, so the loop keeps answering while BlueZ is
//! busy; a pairing's passkey or confirmation comes from the agent (`bluetooth/agent.rs`) and is answered by
//! `Request::BtReply`. A read after each operation sends the connect/disconnect transitions (`Event::BtConnection`).
//! The search of the auto-pairing of controllers (`Request::BtAutoScan`, item 14) stays on until it is asked off, and
//! its pairing (`Request::BtAutoPair`) lets the agent accept a Just Works or a confirmation of that device alone.
//! The D-Bus calls are in `bluetooth/bluez.rs`; this file talks to them through the `Bluez` trait, so the loop is
//! tested with a fake (`bluetooth/tests.rs`). A test fake of BlueZ is in `bluetooth/fake.rs`.

mod agent;
mod bluez;
mod classify;
mod proxies;
#[cfg(test)]
mod dbus_tests;
#[cfg(test)]
mod fake;
#[cfg(test)]
mod tests;

pub use agent::Answers;

use crate::core::{BtDevice, BtOp, BtSnapshot, DeviceKind, Event, Request};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// How often a search re-reads the devices while it runs (the live list).
const TICK: Duration = Duration::from_secs(2);
/// How long the loop sleeps when nothing is due; a request wakes it at once.
const IDLE: Duration = Duration::from_secs(3600);
/// After a BlueZ restart the loop reads every `TICK` for this long, so the agent is registered again once BlueZ is back
/// (the restart drops the agent; a read is what registers it).
const SETTLE: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// How long a pairing (passkey, confirmation and the BlueZ steps) may take (`bt_pair_timeout_s`).
    pub pair_timeout: Duration,
    /// How long a connect or disconnect may take (`bt_connect_timeout_s`).
    pub connect_timeout: Duration,
    /// How long a search runs before the owner stops it (30 s in production).
    pub scan_for: Duration,
}

/// What the owner asks BlueZ for. Every error is text for the log; a missing adapter is not an error (see
/// `snapshot`). The owner keeps one of these for the loop and makes one per job (see `Worker`).
pub trait Bluez: Send {
    /// The adapter, its devices and the search state. Without an adapter, an empty snapshot (`adapter` false).
    fn snapshot(&mut self) -> Result<BtSnapshot, String>;
    fn set_discovery(&mut self, on: bool) -> Result<(), String>;
    fn connect(&mut self, address: &str) -> Result<(), String>;
    fn disconnect(&mut self, address: &str) -> Result<(), String>;
    /// Pair, then trust, then connect. Err only when the pairing failed.
    fn pair(&mut self, address: &str) -> Result<(), String>;
    /// Removes the device's pairing.
    fn forget(&mut self, address: &str) -> Result<(), String>;
    /// Cancels a pairing that waits on the device.
    fn cancel_pair(&mut self, address: &str) -> Result<(), String>;
    /// Restarts `bluetooth.service` through systemd (after the vault restored the pairings).
    fn restart(&mut self) -> Result<(), String>;
}

/// Makes a bus connection for one job, with the given time limit for each call (`method_timeout`).
pub type Worker = Arc<dyn Fn(Duration) -> Box<dyn Bluez> + Send + Sync>;

/// What the loop and its jobs share: the settings, the way to make a job's connection, the agent's answers, and the
/// last snapshot (the transitions are computed against it).
#[derive(Clone)]
pub struct Ctx {
    pub settings: Settings,
    pub worker: Worker,
    pub answers: Arc<Answers>,
    known: Arc<Mutex<Option<BtSnapshot>>>,
}

impl Ctx {
    pub fn new(settings: Settings, worker: Worker, answers: Arc<Answers>) -> Ctx {
        Ctx { settings, worker, answers, known: Arc::new(Mutex::new(None)) }
    }
}

/// Starts the owner thread on the system bus. The receiver gets `Event`s; requests go to the returned sender.
/// Without a system bus the owner runs with no adapter (a quiet state).
pub fn spawn(settings: Settings) -> (Sender<Request>, Receiver<Event>) {
    let (req_tx, req_rx) = mpsc::channel();
    let (ev_tx, ev_rx) = mpsc::channel();
    let answers = Arc::new(Answers::new());
    let worker: Worker = Arc::new(|timeout| match bluez::Dbus::worker(timeout) {
        Ok(dbus) => Box::new(dbus),
        Err(e) => {
            eprintln!("luna: bluetooth: {e}");
            Box::new(Unavailable)
        }
    });
    let ctx = Ctx::new(settings.clone(), worker, answers.clone());
    let link = agent::Link { events: ev_tx.clone(), answers, wait: settings.pair_timeout };
    let spawned = thread::Builder::new().name("luna-bluetooth".into()).spawn(move || {
        let mut bt: Box<dyn Bluez> = match bluez::Dbus::system(link) {
            Ok(dbus) => Box::new(dbus),
            Err(e) => {
                eprintln!("luna: bluetooth: {e}");
                Box::new(Unavailable)
            }
        };
        serve(&ctx, bt.as_mut(), &req_rx, &ev_tx);
    });
    if let Err(e) = spawned {
        eprintln!("luna: bluetooth thread: {e}");
    }
    (req_tx, ev_rx)
}

/// The searches the owner runs: the user's (`until`, stopped by the owner after `scan_for`) and the one that
/// auto-pairing keeps on (`auto`, until the core asks it off). Discovery runs while either is on. `settle` is the end
/// of the reads kept up after a restart of BlueZ (see `SETTLE`).
#[derive(Default)]
struct Search {
    until: Option<Instant>,
    auto: bool,
    settle: Option<Instant>,
}

impl Search {
    fn on(&self) -> bool {
        self.auto || self.until.is_some()
    }
}

/// Changes the searches, and asks BlueZ for discovery only when the running state changes.
fn change_search(bt: &mut dyn Bluez, search: &mut Search, change: impl FnOnce(&mut Search)) {
    let was = search.on();
    change(search);
    if search.on() != was {
        if let Err(e) = bt.set_discovery(search.on()) {
            eprintln!("luna: bluetooth search: {e}");
        }
    }
}

/// Runs until the requests are closed. Sends the first read at once and starts the reconnection of the paired and
/// trusted devices, then answers each request.
pub fn serve(ctx: &Ctx, bt: &mut dyn Bluez, jobs: &Receiver<Request>, out: &Sender<Event>) {
    if !publish(bt, ctx, out) {
        return;
    }
    reconnect_known(ctx, out);
    let mut search = Search::default();
    loop {
        let mut wait = match search.until {
            _ if search.auto => TICK,
            Some(until) => TICK.min(until.saturating_duration_since(Instant::now())),
            None => IDLE,
        };
        if search.settle.is_some() {
            wait = wait.min(TICK);
        }
        match jobs.recv_timeout(wait) {
            Ok(req) => {
                if !handle(req, ctx, bt, out, &mut search) {
                    return;
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if search.until.is_some_and(|until| Instant::now() >= until) {
                    change_search(bt, &mut search, |s| s.until = None);
                }
                if search.settle.is_some_and(|settle| Instant::now() >= settle) {
                    search.settle = None;
                }
                if !publish(bt, ctx, out) {
                    return;
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Answers one request. False when the core is gone. Requests of other owners are ignored.
fn handle(req: Request, ctx: &Ctx, bt: &mut dyn Bluez, out: &Sender<Event>, search: &mut Search) -> bool {
    match req {
        Request::BtRefresh => publish(bt, ctx, out),
        Request::BtScan(on) => {
            let until = on.then(|| Instant::now() + ctx.settings.scan_for);
            change_search(bt, search, |s| s.until = until);
            publish(bt, ctx, out)
        }
        Request::BtAutoScan(on) => {
            change_search(bt, search, |s| s.auto = on);
            publish(bt, ctx, out)
        }
        Request::BtAutoPair { address } => {
            let timeout = ctx.settings.pair_timeout;
            // The agent accepts this device's confirmation while the pairing runs (cleared when it ends), and it
            // answers the device at all only while the mark of the pairing is there.
            let answers = ctx.answers.clone();
            answers.set_auto(Some(address.clone()));
            let mark = ctx.answers.mark_pairing(&address);
            job(ctx, out, timeout, BtOp::Pair, address.clone(), move |w| {
                let _mark = mark;
                let result = w.pair(&address);
                answers.set_auto(None);
                result
            }, true);
            true
        }
        Request::BtConnect { address } => {
            let timeout = ctx.settings.connect_timeout;
            job(ctx, out, timeout, BtOp::Connect, address.clone(), move |w| w.connect(&address), false);
            true
        }
        Request::BtDisconnect { address } => {
            let timeout = ctx.settings.connect_timeout;
            job(ctx, out, timeout, BtOp::Disconnect, address.clone(), move |w| w.disconnect(&address), false);
            true
        }
        Request::BtPair { address } => {
            let timeout = ctx.settings.pair_timeout;
            let mark = ctx.answers.mark_pairing(&address);
            job(ctx, out, timeout, BtOp::Pair, address.clone(), move |w| {
                let _mark = mark;
                w.pair(&address)
            }, true);
            true
        }
        Request::BtForget { address } => {
            let timeout = ctx.settings.connect_timeout;
            job(ctx, out, timeout, BtOp::Forget, address.clone(), move |w| w.forget(&address), false);
            true
        }
        Request::BtReply { accept } => {
            ctx.answers.answer(accept);
            true
        }
        Request::BtRestart => {
            // Answered by the next reads (the restart takes a moment; the loop reads on its own tick for SETTLE).
            search.settle = Some(Instant::now() + SETTLE);
            let timeout = ctx.settings.connect_timeout;
            let worker = ctx.worker.clone();
            thread::spawn(move || {
                if let Err(e) = worker(timeout).restart() {
                    eprintln!("luna: bluetooth restart: {e}");
                }
            });
            true
        }
        Request::BtCancelPair { address } => {
            // The waiting agent call is rejected at once; the pairing job then ends with its own result. BlueZ is
            // asked to cancel too, on a connection of its own (the pairing call may still be on the other one).
            ctx.answers.answer(false);
            let timeout = ctx.settings.connect_timeout;
            let worker = ctx.worker.clone();
            thread::spawn(move || {
                if let Err(e) = worker(timeout).cancel_pair(&address) {
                    eprintln!("luna: bluetooth cancel: {e}");
                }
            });
            true
        }
        _ => true,
    }
}

/// Runs one operation on its own thread and connection: its result, then the ConfigDirty of a pairing that
/// worked, then a fresh read (with the transitions).
fn job<F>(ctx: &Ctx, out: &Sender<Event>, timeout: Duration, op: BtOp, address: String, work: F, pairing: bool)
where
    F: FnOnce(&mut dyn Bluez) -> Result<(), String> + Send + 'static,
{
    let ctx = ctx.clone();
    let out = out.clone();
    thread::spawn(move || {
        let mut bt = (ctx.worker)(timeout);
        let result = work(bt.as_mut());
        let ok = result.is_ok();
        if let Err(e) = &result {
            eprintln!("luna: bluetooth {op:?}: {e}");
        }
        let _ = out.send(Event::BtOpResult { address, op, ok });
        if pairing && ok {
            let _ = out.send(Event::ConfigDirty);
        }
        publish(bt.as_mut(), &ctx, &out);
    });
}

/// Connects the paired and trusted devices that are not connected, one after the other, on one job.
fn reconnect_known(ctx: &Ctx, out: &Sender<Event>) {
    let known = ctx.known.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default();
    let wanted: Vec<String> = known
        .devices
        .iter()
        .filter(|d| d.paired && d.trusted && !d.connected)
        .map(|d| d.address.clone())
        .collect();
    if wanted.is_empty() {
        return;
    }
    let ctx = ctx.clone();
    let out = out.clone();
    thread::spawn(move || {
        let mut bt = (ctx.worker)(ctx.settings.connect_timeout);
        for address in &wanted {
            if let Err(e) = bt.connect(address) {
                eprintln!("luna: bluetooth reconnect: {e}");
            }
        }
        publish(bt.as_mut(), &ctx, &out);
    });
}

/// Reads the state, sends the connect/disconnect transitions since the last read, then the read itself. False when
/// the core is gone.
fn publish(bt: &mut dyn Bluez, ctx: &Ctx, out: &Sender<Event>) -> bool {
    let snapshot = bt.snapshot().unwrap_or_else(|e| {
        eprintln!("luna: bluetooth read: {e}");
        BtSnapshot::default()
    });
    // The agent answers for the gamepads of this read (they cannot type a code).
    let gamepads = snapshot.devices.iter().filter(|d| d.kind == DeviceKind::Controller).map(|d| d.address.clone()).collect();
    ctx.answers.set_gamepads(gamepads);
    let mut known = ctx.known.lock().unwrap_or_else(|e| e.into_inner());
    for event in transitions(known.as_ref(), &snapshot) {
        if out.send(event).is_err() {
            return false;
        }
    }
    *known = Some(snapshot.clone());
    out.send(Event::Bluetooth(snapshot)).is_ok()
}

/// The connect and disconnect transitions between two reads. The first read has none (what was connected before
/// Luna started is not news). A device that vanished while connected counts as disconnected.
pub fn transitions(prev: Option<&BtSnapshot>, next: &BtSnapshot) -> Vec<Event> {
    let Some(prev) = prev else { return Vec::new() };
    let was = |address: &str| prev.devices.iter().find(|d| d.address == address).is_some_and(|d| d.connected);
    let mut out = Vec::new();
    for d in &next.devices {
        if d.connected != was(&d.address) {
            out.push(transition(d, d.connected));
        }
    }
    for d in &prev.devices {
        let still = next.devices.iter().any(|n| n.address == d.address);
        if d.connected && !still {
            out.push(transition(d, false));
        }
    }
    out
}

fn transition(d: &BtDevice, connected: bool) -> Event {
    let name = if d.name.is_empty() { d.address.clone() } else { d.name.clone() };
    Event::BtConnection { address: d.address.clone(), name, kind: d.kind, connected }
}

/// Without a system bus or BlueZ: no adapter, and every operation fails.
struct Unavailable;

impl Bluez for Unavailable {
    fn snapshot(&mut self) -> Result<BtSnapshot, String> {
        Ok(BtSnapshot::default())
    }
    fn set_discovery(&mut self, _: bool) -> Result<(), String> {
        Err("no Bluetooth adapter".into())
    }
    fn connect(&mut self, _: &str) -> Result<(), String> {
        Err("no Bluetooth adapter".into())
    }
    fn disconnect(&mut self, _: &str) -> Result<(), String> {
        Err("no Bluetooth adapter".into())
    }
    fn pair(&mut self, _: &str) -> Result<(), String> {
        Err("no Bluetooth adapter".into())
    }
    fn forget(&mut self, _: &str) -> Result<(), String> {
        Err("no Bluetooth adapter".into())
    }
    fn cancel_pair(&mut self, _: &str) -> Result<(), String> {
        Err("no Bluetooth adapter".into())
    }
    fn restart(&mut self) -> Result<(), String> {
        Err("no Bluetooth adapter".into())
    }
}
