//! The auto-pairing policy: the search on and off, the known controllers first, the new ones paired one at a time,
//! the headset and the keyboard left alone, the toast of a pairing, and the setting in Settings row 5.

use crate::core::{Action, BtDevice, BtOp, BtSnapshot, Core, DeviceKind, Event, Request};
use std::time::Duration;

const PAD: &str = "00:00:00:00:00:0A";
const HEADSET: &str = "00:00:00:00:00:03";
const KEYBOARD: &str = "00:00:00:00:00:06";

fn dev(address: &str, name: &str, kind: DeviceKind) -> BtDevice {
    BtDevice {
        address: address.into(),
        name: name.into(),
        kind,
        paired: false,
        trusted: false,
        connected: false,
        battery: None,
        rssi: Some(-60),
    }
}

fn read(devices: Vec<BtDevice>) -> Event {
    Event::Bluetooth(BtSnapshot { adapter: true, powered: true, discovering: true, devices })
}

fn fresh() -> Core {
    Core::new("en", 100)
}

fn pair_ok(address: &str) -> Event {
    Event::BtOpResult { address: address.into(), op: BtOp::Pair, ok: true }
}

#[test]
fn with_no_controller_the_search_goes_on_and_the_known_controllers_connect_first() {
    let mut pad = dev("00:00:00:00:00:01", "Xbox", DeviceKind::Controller);
    pad.paired = true;
    pad.trusted = true;
    let mut c = fresh();
    let reqs = c.apply_event(read(vec![pad]));
    assert_eq!(
        reqs,
        vec![Request::BtConnect { address: "00:00:00:00:00:01".into() }, Request::BtAutoScan(true)],
        "the paired controller is connected before the search is asked on"
    );
    assert!(c.autopad_banner());
}

#[test]
fn no_adapter_means_no_search_and_no_banner() {
    let mut c = fresh();
    let quiet = Event::Bluetooth(BtSnapshot::default());
    assert!(c.apply_event(quiet).is_empty());
    assert!(!c.autopad_banner());
}

#[test]
fn a_controller_stops_the_search_and_its_absence_resumes_it() {
    let mut c = fresh();
    c.apply_event(read(vec![]));
    assert_eq!(c.set_pads(1), vec![Request::BtAutoScan(false)], "a gamepad appeared");
    assert!(!c.autopad_banner());
    assert_eq!(c.set_pads(0), vec![Request::BtAutoScan(true)], "the count is back to zero");
    assert!(c.autopad_banner());
}

#[test]
fn a_stream_stops_the_search_and_its_end_resumes_it() {
    let mut c = fresh();
    c.apply_event(read(vec![]));
    c.playing = Some("Desktop".into());
    assert_eq!(c.apply_event(read(vec![])), vec![Request::BtAutoScan(false)]);
    c.playing = None;
    assert_eq!(c.apply_event(Event::StreamEnded { started: true }), vec![Request::BtAutoScan(true)]);
}

#[test]
fn a_new_gamepad_is_paired_and_a_headset_or_a_keyboard_is_not() {
    let mut c = fresh();
    let devices = vec![
        dev(HEADSET, "Fone", DeviceKind::Audio),
        dev(KEYBOARD, "Teclado", DeviceKind::Input),
        dev(PAD, "Wireless Controller", DeviceKind::Controller),
    ];
    let reqs = c.apply_event(read(devices));
    assert_eq!(reqs, vec![Request::BtAutoScan(true), Request::BtAutoPair { address: PAD.into() }]);
}

#[test]
fn a_failed_controller_is_tried_again_only_after_the_cooldown() {
    // Fake clock: the core's time is set by the test, the way the bridge sets it.
    let secs = |s: u64| Duration::from_secs(s);
    let mut c = fresh();
    let devices = || vec![dev(PAD, "Wireless Controller", DeviceKind::Controller)];
    c.set_clock(secs(0));
    assert_eq!(c.apply_event(read(devices())), vec![Request::BtAutoScan(true), Request::BtAutoPair { address: PAD.into() }]);
    let failed = Event::BtOpResult { address: PAD.into(), op: BtOp::Pair, ok: false };
    assert!(c.apply_event(failed).is_empty(), "no new request right after the failure");
    assert!(c.toasts().is_empty(), "a failed pairing gives no toast");
    c.set_clock(secs(14));
    assert!(c.apply_event(read(devices())).is_empty(), "still cooling down at 14 s");
    c.set_clock(secs(15));
    assert_eq!(c.apply_event(read(devices())), vec![Request::BtAutoPair { address: PAD.into() }], "retried at 15 s");
    let failed_again = Event::BtOpResult { address: PAD.into(), op: BtOp::Pair, ok: false };
    c.apply_event(failed_again);
    c.set_clock(secs(29));
    assert!(c.apply_event(read(devices())).is_empty(), "at most once per cooldown");
    c.set_clock(secs(30));
    assert_eq!(c.apply_event(read(devices())), vec![Request::BtAutoPair { address: PAD.into() }]);
}

#[test]
fn the_cooldown_holds_across_a_stop_and_a_resume() {
    let secs = |s: u64| Duration::from_secs(s);
    let mut c = fresh();
    c.set_clock(secs(0));
    c.apply_event(read(vec![dev(PAD, "Wireless Controller", DeviceKind::Controller)]));
    c.apply_event(Event::BtOpResult { address: PAD.into(), op: BtOp::Pair, ok: false });
    c.set_clock(secs(1));
    c.set_pads(1);
    c.set_pads(0);
    c.set_clock(secs(5));
    assert!(c.apply_event(read(vec![dev(PAD, "Wireless Controller", DeviceKind::Controller)])).is_empty(), "a resume does not reset the cooldown");
}

#[test]
fn a_pairing_gives_no_toast_of_its_own_the_controller_connection_does() {
    // The controller's toast comes from the input layer when it connects (one toast per controller, see toast.rs).
    let mut c = fresh();
    c.apply_event(read(vec![dev(PAD, "Wireless Controller", DeviceKind::Controller)]));
    c.apply_event(pair_ok(PAD));
    assert!(c.toasts().is_empty());
    c.toast_pad(true, "Wireless Controller", None);
    assert_eq!(c.toasts().len(), 1);
}

#[test]
fn a_pairing_the_user_asked_for_gives_no_toast() {
    let mut c = fresh();
    c.apply_event(read(vec![]));
    c.apply_event(pair_ok(PAD));
    assert!(c.toasts().is_empty());
}

#[test]
fn settings_row_five_turns_the_setting_off_and_the_search_stops() {
    let mut c = fresh();
    c.apply_event(read(vec![]));
    c.apply(Action::TabNext);
    c.apply(Action::Down);
    for _ in 0..5 {
        c.apply(Action::Down);
    }
    let reqs = c.apply(Action::Accept);
    assert!(!c.auto_pad());
    assert_eq!(
        reqs,
        vec![
            Request::SavePrefs {
                lang: "en".into(),
                text_scale: 100,
                auto_pad: false,
                audio_sink: String::new(),
                display_mode: "auto".into(),
                display_output: String::new(),
            },
            Request::BtAutoScan(false)
        ]
    );
}
