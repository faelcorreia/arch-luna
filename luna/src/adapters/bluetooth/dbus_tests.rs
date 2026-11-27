//! D-Bus tests of the owner against the fake BlueZ (`bluetooth/fake.rs`). Run under `dbus-run-session`. The agent
//! is served on the main connection; a pairing's confirmation is answered from a thread of the test, as the user
//! would answer it (A or B), and the passkey shows up as an `Event::BtPrompt`.

use super::agent::{Answers, Link};
use super::{serve, Ctx, Settings, Worker};
use super::bluez::Dbus;
use super::fake::{self, PairMode, Shared, SERIAL};
use super::Bluez;
use crate::core::{BtSnapshot, Core, DeviceKind, Event, PromptKind, Request};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};
use zbus::blocking::Connection;

const WAIT: Duration = Duration::from_secs(5);
const HEADSET: &str = "00:11:22:33:44:03";
const SPEAKER: &str = "00:11:22:33:44:04";
const UNNAMED: &str = "00:11:22:33:44:05";
const XBOX: &str = "00:11:22:33:44:01";
const FAR: &str = "00:11:22:33:44:07";
const LEGACY_KEYS: &str = "00:11:22:33:44:08";
const LEGACY_PAD: &str = "00:11:22:33:44:09";
const APPEARING: &str = "00:11:22:33:44:0A";

/// The owner's main connection (it serves the agent), a job's connection, the events it sends and the answers.
struct Rig {
    _guard: MutexGuard<'static, ()>,
    _server: Connection,
    main: Dbus,
    job: Dbus,
    events: Receiver<Event>,
    answers: Arc<Answers>,
}

fn rig(state: Shared) -> Rig {
    let guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let server = fake::serve(state).expect("fake BlueZ on the session bus (run under dbus-run-session)");
    let (tx, rx) = mpsc::channel();
    let answers = Arc::new(Answers::new());
    let link = Link { events: tx, answers: answers.clone(), wait: WAIT };
    let main = Dbus::on(Connection::session().expect("session bus"), link).expect("agent served");
    let job = Dbus::job_on(Connection::session().expect("session bus"));
    Rig { _guard: guard, _server: server, main, job, events: rx, answers }
}

/// Waits for the next prompt (bounded), and answers it as the user would: a confirmation or a typed code gets the
/// answer; a code only shown gets none.
fn answer_prompt(events: Receiver<Event>, answers: Arc<Answers>, accept: bool) -> thread::JoinHandle<Option<Event>> {
    thread::spawn(move || {
        let prompt = events.recv_timeout(WAIT).ok()?;
        if let Event::BtPrompt { kind, .. } = &prompt {
            if *kind != PromptKind::Show {
                answers.answer(accept);
            }
        }
        Some(prompt)
    })
}

/// The events receiver, taken out of the rig (a test that answers a prompt on another thread owns it).
fn take_events(r: &mut Rig) -> Receiver<Event> {
    std::mem::replace(&mut r.events, mpsc::channel().1)
}

/// A read, as the owner makes it: the agent learns the gamepads of the read (they answer their own codes).
fn snapshot(r: &mut Rig) -> BtSnapshot {
    let s = r.main.snapshot().expect("snapshot");
    r.answers.set_gamepads(s.devices.iter().filter(|d| d.kind == DeviceKind::Controller).map(|d| d.address.clone()).collect());
    s
}

fn device<'a>(s: &'a BtSnapshot, address: &str) -> Option<&'a crate::core::BtDevice> {
    s.devices.iter().find(|d| d.address == address)
}

#[test]
fn reads_the_adapter_and_the_known_devices_with_their_kind_and_battery() {
    let state = fake::seeded();
    let mut r = rig(state);
    let s = snapshot(&mut r);
    assert!(s.adapter && s.powered && !s.discovering);
    let xbox = device(&s, XBOX).expect("paired controller is listed");
    assert_eq!(xbox.kind, crate::core::DeviceKind::Controller);
    assert_eq!(xbox.battery, Some(80));
    assert!(xbox.paired && xbox.trusted && !xbox.connected);
    assert!(device(&s, "00:11:22:33:44:02").is_some_and(|d| d.connected));
    assert!(device(&s, HEADSET).is_none(), "a device in range is listed only during a search");
}

#[test]
fn the_agent_is_registered_with_bluez_on_the_first_read() {
    let state = fake::seeded();
    let mut r = rig(state.clone());
    snapshot(&mut r);
    assert!(state.lock().unwrap().agent.is_some(), "the main connection registers the agent");
}

#[test]
fn a_search_lists_the_devices_in_range_with_their_signal_and_stops() {
    let state = fake::seeded();
    let mut r = rig(state);
    r.main.set_discovery(true).expect("search on");
    let s = snapshot(&mut r);
    assert!(s.discovering);
    let headset = device(&s, HEADSET).expect("in range while searching");
    assert_eq!(headset.rssi, Some(-55));
    assert_eq!(headset.kind, crate::core::DeviceKind::Audio);
    assert_eq!(device(&s, UNNAMED).map(|d| d.name.clone()), Some(String::new()), "a device with no name is listed too");
    r.main.set_discovery(false).expect("search off");
    let s = snapshot(&mut r);
    assert!(!s.discovering && device(&s, HEADSET).is_none());
}

#[test]
fn connect_and_disconnect_change_the_connected_state() {
    let state = fake::seeded();
    let mut r = rig(state.clone());
    r.job.connect(XBOX).expect("connect");
    assert!(device(&snapshot(&mut r), XBOX).is_some_and(|d| d.connected));
    r.job.disconnect(XBOX).expect("disconnect");
    assert!(device(&snapshot(&mut r), XBOX).is_some_and(|d| !d.connected));
    assert!(state.lock().unwrap().log.iter().any(|l| l == "connect 00:11:22:33:44:01"));
}

#[test]
fn a_confirmed_pairing_pairs_trusts_and_connects_the_headset() {
    let state = fake::seeded();
    let mut r = rig(state.clone());
    r.main.set_discovery(true).unwrap();
    snapshot(&mut r);
    let prompt = answer_prompt(take_events(&mut r), r.answers.clone(), true);
    let _mark = r.answers.mark_pairing(HEADSET);
    r.job.pair(HEADSET).expect("pair ok");
    let Some(Event::BtPrompt { address, code, kind }) = prompt.join().unwrap() else { panic!("no prompt") };
    assert_eq!((address.as_str(), code.as_str(), kind), (HEADSET, "123456", PromptKind::Confirm));
    let s = snapshot(&mut r);
    let headset = device(&s, HEADSET).expect("paired device");
    assert!(headset.paired && headset.trusted && headset.connected, "pair, trust and connect");
    let log = state.lock().unwrap().log.clone();
    assert!(log.contains(&format!("agent RequestConfirmation {HEADSET}")));
}

#[test]
fn a_passkey_is_shown_to_the_owner_and_the_pairing_goes_on() {
    let state = fake::seeded();
    let mut r = rig(state);
    r.main.set_discovery(true).unwrap();
    snapshot(&mut r);
    let _mark = r.answers.mark_pairing(SPEAKER);
    r.job.pair(SPEAKER).expect("passkey pairing ok");
    let shown = r.events.recv_timeout(WAIT).expect("the passkey");
    assert_eq!(
        shown,
        Event::BtPrompt { address: SPEAKER.into(), code: "654321".into(), kind: PromptKind::Show },
        "a passkey typed on the device is shown, no answer is asked"
    );
    assert!(device(&snapshot(&mut r), SPEAKER).is_some_and(|d| d.paired));
}

#[test]
fn a_confirmation_answered_no_fails_the_pairing() {
    let state = fake::seeded();
    let mut r = rig(state);
    r.main.set_discovery(true).unwrap();
    snapshot(&mut r);
    let prompt = answer_prompt(take_events(&mut r), r.answers.clone(), false);
    let _mark = r.answers.mark_pairing(UNNAMED);
    assert!(r.job.pair(UNNAMED).is_err(), "the agent rejected: BlueZ reports the pairing failed");
    assert!(prompt.join().unwrap().is_some());
    assert!(device(&snapshot(&mut r), UNNAMED).is_some_and(|d| !d.paired));
}

/// A legacy keyboard asks for a PIN: Luna makes the code, shows it as typed-on-the-device, and gives the same code to
/// BlueZ on A. The fake records the code BlueZ got back.
#[test]
fn a_legacy_keyboard_gets_the_code_luna_shows_when_the_user_says_it_is_typed() {
    let state = fake::seeded();
    let mut r = rig(state.clone());
    r.main.set_discovery(true).unwrap();
    snapshot(&mut r);
    let prompt = answer_prompt(take_events(&mut r), r.answers.clone(), true);
    let _mark = r.answers.mark_pairing(LEGACY_KEYS);
    r.job.pair(LEGACY_KEYS).expect("pairing with the typed PIN");
    let Some(Event::BtPrompt { code, kind, .. }) = prompt.join().unwrap() else { panic!("no prompt") };
    assert_eq!(kind, PromptKind::Type, "the code is typed on the device, A when done");
    assert_eq!(code.len(), 6);
    assert!(state.lock().unwrap().log.contains(&format!("pin {code}")), "BlueZ got the code that was shown");
    assert!(device(&snapshot(&mut r), LEGACY_KEYS).is_some_and(|d| d.paired));
}

/// A gamepad cannot type a code: a passkey request gets 0 at once, with no prompt on the screen.
#[test]
fn a_legacy_controller_is_answered_with_passkey_zero_without_a_prompt() {
    let state = fake::seeded();
    let mut r = rig(state.clone());
    r.main.set_discovery(true).unwrap();
    snapshot(&mut r);
    let events = take_events(&mut r);
    let _mark = r.answers.mark_pairing(LEGACY_PAD);
    r.job.pair(LEGACY_PAD).expect("pairing answered by the agent");
    assert!(state.lock().unwrap().log.iter().any(|l| l == "passkey 000000"), "BlueZ got passkey 0");
    assert!(!events.try_iter().any(|e| matches!(e, Event::BtPrompt { .. })), "no prompt for a gamepad");
}

/// A gamepad that asks for a PIN gets `0000` at once, with no prompt (manual pairing and auto-pairing alike).
#[test]
fn a_gamepad_asked_for_a_pin_gets_0000_without_a_prompt() {
    let state = fake::seeded();
    state.lock().unwrap().devices.iter_mut().find(|d| d.address == LEGACY_PAD).expect("pad").pair = PairMode::TypePin;
    let mut r = rig(state.clone());
    r.main.set_discovery(true).unwrap();
    snapshot(&mut r);
    let events = take_events(&mut r);
    let _mark = r.answers.mark_pairing(LEGACY_PAD);
    r.job.pair(LEGACY_PAD).expect("pairing answered by the agent");
    assert!(state.lock().unwrap().log.iter().any(|l| l == "pin 0000"), "BlueZ got 0000");
    assert!(!events.try_iter().any(|e| matches!(e, Event::BtPrompt { .. })), "no prompt for a gamepad");
}

/// A keyboard asked for a PIN keeps the on-screen code: the prompt comes, and the code is the one BlueZ gets.
#[test]
fn a_keyboard_asked_for_a_pin_still_shows_the_on_screen_code() {
    let state = fake::seeded();
    let mut r = rig(state.clone());
    r.main.set_discovery(true).unwrap();
    snapshot(&mut r);
    let prompt = answer_prompt(take_events(&mut r), r.answers.clone(), true);
    let _mark = r.answers.mark_pairing(LEGACY_KEYS);
    r.job.pair(LEGACY_KEYS).expect("pairing with the typed PIN");
    let Some(Event::BtPrompt { code, kind, .. }) = prompt.join().unwrap() else { panic!("no prompt") };
    assert_eq!(kind, PromptKind::Type);
    assert_ne!(code, "0000", "a keyboard types a code that Luna makes");
    assert!(state.lock().unwrap().log.contains(&format!("pin {code}")));
}

/// The policy and the owner together: while the search is on, a controller that comes into range is paired,
/// trusted and connected by the core's request, with no user step; a headset in range is not paired. The core gets
/// the owner's reads and its requests go back to the owner, as `main.rs` wires them. Bounded by a deadline.
#[test]
fn a_controller_that_appears_is_paired_by_the_policy_and_a_headset_is_not() {
    let state = fake::seeded();
    state.lock().unwrap().devices.iter_mut().find(|d| d.address == LEGACY_PAD).expect("pad").near = false;
    let guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let server = fake::serve(state.clone()).expect("fake BlueZ on the session bus");
    let (ev_tx, ev_rx) = mpsc::channel();
    let answers = Arc::new(Answers::new());
    let link = Link { events: ev_tx.clone(), answers: answers.clone(), wait: WAIT };
    let mut main = Dbus::on(Connection::session().expect("session bus"), link).expect("agent served");
    let (req_tx, req_rx) = mpsc::channel::<Request>();
    let worker: Worker = Arc::new(|_| -> Box<dyn Bluez> { Box::new(Dbus::job_on(Connection::session().expect("session bus"))) });
    let settings = Settings { pair_timeout: WAIT, connect_timeout: WAIT, scan_for: Duration::from_secs(30) };
    let ctx = Ctx::new(settings, worker, answers);
    let owner = thread::spawn(move || serve(&ctx, &mut main, &req_rx, &ev_tx));
    let mut core = Core::new("en", 100);
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut appeared = false;
    let mut paired = false;
    while !paired && Instant::now() < deadline {
        let Ok(ev) = ev_rx.recv_timeout(Duration::from_millis(200)) else { continue };
        if !appeared && matches!(ev, Event::Bluetooth(_)) {
            state.lock().unwrap().devices.iter_mut().find(|d| d.address == APPEARING).expect("controller").near = true;
            appeared = true;
        }
        for req in core.apply_event(ev) {
            let _ = req_tx.send(req);
        }
        paired = state.lock().unwrap().devices.iter().any(|d| d.address == APPEARING && d.paired && d.connected);
    }
    drop(req_tx);
    owner.join().expect("owner loop");
    let s = state.lock().unwrap();
    let pad = s.devices.iter().find(|d| d.address == APPEARING).expect("controller");
    assert!(pad.paired && pad.trusted && pad.connected, "paired, trusted and connected by the policy");
    assert!(s.log.contains(&format!("agent RequestConfirmation {APPEARING}")), "Just Works or confirmation accepted");
    assert!(!s.devices.iter().find(|d| d.address == HEADSET).expect("headset").paired, "a headset is not paired");
    assert!(!s.log.iter().any(|l| l == &format!("pair {HEADSET}")), "BlueZ was never asked to pair the headset");
    assert!(core.toasts().iter().all(|t| t.name != "Wireless Controller"), "the controller's toast comes from the input layer");
    drop(server);
    drop(guard);
}

/// B on a typed code rejects it: BlueZ gets an error and the device stays unpaired.
#[test]
fn a_typed_code_rejected_with_b_fails_the_pairing() {
    let state = fake::seeded();
    let mut r = rig(state);
    r.main.set_discovery(true).unwrap();
    snapshot(&mut r);
    let prompt = answer_prompt(take_events(&mut r), r.answers.clone(), false);
    let _mark = r.answers.mark_pairing(LEGACY_KEYS);
    assert!(r.job.pair(LEGACY_KEYS).is_err());
    assert!(prompt.join().unwrap().is_some());
    assert!(device(&snapshot(&mut r), LEGACY_KEYS).is_some_and(|d| !d.paired));
}

#[test]
fn a_device_not_in_pairing_mode_fails_without_asking_the_agent() {
    let state = fake::seeded();
    let mut r = rig(state.clone());
    r.main.set_discovery(true).unwrap();
    snapshot(&mut r);
    assert!(r.job.pair(FAR).is_err());
    let log = state.lock().unwrap().log.clone();
    assert!(log.contains(&format!("pair {FAR}")) && !log.iter().any(|l| l.contains(FAR) && l.starts_with("agent")));
    assert_eq!(PairMode::NotInRange, state.lock().unwrap().devices.iter().find(|d| d.address == FAR).unwrap().pair);
}

/// A pairing a device starts by itself (Luna did not ask for it) is refused: no prompt, no code, BlueZ fails it.
#[test]
fn a_pairing_no_one_started_in_luna_is_refused_by_the_agent_without_a_prompt() {
    let state = fake::seeded();
    let mut r = rig(state.clone());
    r.main.set_discovery(true).unwrap();
    snapshot(&mut r);
    assert!(r.job.pair(HEADSET).is_err(), "the agent refused the confirmation");
    assert!(r.job.pair(LEGACY_KEYS).is_err(), "the agent refused the PIN");
    assert!(r.job.pair(LEGACY_PAD).is_err(), "a gamepad gets no 0000 either, unless Luna started the pairing");
    assert!(!r.events.try_iter().any(|e| matches!(e, Event::BtPrompt { .. })), "no prompt was shown");
    assert!(!state.lock().unwrap().log.iter().any(|l| l.starts_with("pin ") || l.starts_with("passkey ")));
    assert!(device(&snapshot(&mut r), HEADSET).is_some_and(|d| !d.paired));
}

/// BlueZ restarts (a new one takes the name, with no agent): the next read registers the agent again.
#[test]
fn a_bluez_restart_drops_the_agent_and_the_next_read_registers_it_again() {
    let state = fake::seeded();
    let mut r = rig(state.clone());
    r.main.set_discovery(true).unwrap();
    snapshot(&mut r);
    drop(std::mem::replace(&mut r._server, Connection::session().expect("session bus")));
    r._server = fake::serve(state.clone()).expect("the new BlueZ takes the name");
    assert!(state.lock().unwrap().agent.is_none(), "the new BlueZ has no agent");
    snapshot(&mut r);
    assert!(state.lock().unwrap().agent.is_some(), "the next read registers the agent with the new BlueZ");
    r.main.set_discovery(true).unwrap();
    let _mark = r.answers.mark_pairing(HEADSET);
    let prompt = answer_prompt(take_events(&mut r), r.answers.clone(), true);
    r.job.pair(HEADSET).expect("pairing after the restart");
    assert!(prompt.join().unwrap().is_some());
    assert!(state.lock().unwrap().log.contains(&format!("agent RequestConfirmation {HEADSET}")));
}

#[test]
fn forget_removes_the_pairing_and_the_device_leaves_the_known_list() {
    let state = fake::seeded();
    let mut r = rig(state);
    r.main.forget(XBOX).expect("forget");
    assert!(device(&snapshot(&mut r), XBOX).is_none());
}

#[test]
fn cancel_asks_bluez_to_stop_the_pairing_of_the_device() {
    let state = fake::seeded();
    let mut r = rig(state.clone());
    r.job.cancel_pair(HEADSET).expect("cancel");
    assert!(state.lock().unwrap().log.contains(&format!("cancel {HEADSET}")));
}

#[test]
fn without_an_adapter_the_read_is_empty_and_the_operations_fail_quietly() {
    let state = fake::without_adapter();
    let mut r = rig(state);
    let s = snapshot(&mut r);
    assert_eq!(s, BtSnapshot::default());
    assert!(r.main.set_discovery(true).is_err());
    assert!(r.job.connect(XBOX).is_err());
}

#[test]
fn with_no_bluez_on_the_bus_the_read_is_quiet() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut dbus = Dbus::job_on(Connection::session().expect("session bus"));
    assert_eq!(dbus.snapshot().expect("a quiet read, not an error"), BtSnapshot::default());
}

/// Serves the fake BlueZ for `scripts/shot.sh` (`SHOT_BT=fake`), for `FAKE_BT_SECONDS` (default 120). Run it under
/// `dbus-run-session`: `cargo test serve_for_bt_screenshots -- --ignored`.
#[test]
#[ignore]
fn serve_for_bt_screenshots() {
    let state = fake::seeded();
    {
        let mut s = state.lock().unwrap();
        // Quiet by default: the legacy controller in range would put its passkey on Home. FAKE_BT_APPEAR=1 brings a
        // controller into range, which the auto-pairing then pairs (the notice on Home).
        for d in s.devices.iter_mut().filter(|d| d.address == LEGACY_PAD) {
            d.near = false;
        }
        if std::env::var_os("FAKE_BT_APPEAR").is_some() {
            for d in s.devices.iter_mut().filter(|d| d.address == APPEARING) {
                d.near = true;
            }
        }
    }
    let _server = fake::serve(state).expect("fake BlueZ on the session bus");
    let secs: u64 = std::env::var("FAKE_BT_SECONDS").ok().and_then(|v| v.parse().ok()).unwrap_or(120);
    thread::sleep(Duration::from_secs(secs));
}
