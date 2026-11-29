//! The reconnection policy (item 14, item 61): the search on and off, the known controllers connected first, and no
//! new device paired by itself (a headset, a keyboard, a new controller alike); the toast of a pairing the user asked
//! for, and the setting in Settings row 5.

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
fn a_new_controller_in_range_is_not_paired_by_itself_however_often_it_is_seen() {
    let mut c = fresh();
    let devices = || {
        vec![
            dev(HEADSET, "Fone", DeviceKind::Audio),
            dev(KEYBOARD, "Teclado", DeviceKind::Input),
            dev(PAD, "Wireless Controller", DeviceKind::Controller),
        ]
    };
    assert_eq!(c.apply_event(read(devices())), vec![Request::BtAutoScan(true)], "only the search, no pairing");
    for s in [5, 30, 120] {
        c.set_clock(Duration::from_secs(s));
        assert!(c.apply_event(read(devices())).is_empty(), "nothing asked at {s} s");
    }
    assert!(c.autopad_banner(), "the banner stays: the user is told to connect or pair one");
}

#[test]
fn a_paired_controller_that_is_not_connected_is_connected_once_per_arming() {
    let mut pad = dev(PAD, "Xbox", DeviceKind::Controller);
    pad.paired = true;
    let mut c = fresh();
    assert_eq!(c.apply_event(read(vec![pad.clone()])), vec![Request::BtConnect { address: PAD.into() }, Request::BtAutoScan(true)]);
    assert!(c.apply_event(read(vec![pad])).is_empty(), "no second connect while the search is on");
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
                bitrate: 0,
           },
            Request::BtAutoScan(false)
        ]
    );
}
