//! Toast tests: the queue limit, the expiry, the dedupe, the event-to-toast mapping, no toasts during a stream, and
//! that a toast takes neither focus nor input.

use super::*;
use crate::core::{Action, AudioSnapshot, Connectivity, Core, DeviceKind, Event, Focus, NetSnapshot, Sink, SinkKind};

fn at(c: &mut Core, s: f64) {
    c.set_clock(Duration::from_secs_f64(s));
}

fn names(c: &Core) -> Vec<String> {
    c.toasts().iter().map(|t| t.name.clone()).collect()
}

fn pad(c: &mut Core, name: &str) {
    c.toast_pad(true, name, None);
}

fn net(online: bool, name: &str) -> Event {
    let link = online.then(|| crate::core::ActiveLink { name: name.into(), ..Default::default() });
    Event::Network(NetSnapshot {
        connectivity: if online { Connectivity::Full } else { Connectivity::Offline },
        link,
        ..Default::default()
    })
}

fn sink(name: &str, description: &str) -> Sink {
    Sink { name: name.into(), description: description.into(), kind: SinkKind::Other }
}

fn audio(default: &str) -> Event {
    Event::Audio(AudioSnapshot {
        sinks: vec![sink("hdmi", "HDMI"), sink("fone", "Headset")],
        default: Some(default.into()),
        volume: 100,
        muted: false,
        profiles: vec![],
    })
}

fn bt_device(address: &str, name: &str, kind: DeviceKind, connected: bool) -> Event {
    Event::BtConnection { address: address.into(), name: name.into(), kind, connected }
}

#[test]
fn at_most_three_toasts_are_on_screen_and_the_rest_wait_in_order() {
    let mut c = Core::new("en", 100);
    for (t, name) in [(0.0, "A"), (1.0, "B"), (2.0, "C"), (2.5, "D")] {
        at(&mut c, t);
        pad(&mut c, name);
    }
    assert_eq!(names(&c), ["A", "B", "C"]);
    assert_eq!(c.toasts.pending.len(), 1, "the fourth waits");
    at(&mut c, 4.0);
    assert!(c.expire_toasts());
    assert_eq!(names(&c), ["B", "C", "D"], "the waiting one takes the first free slot");
}

#[test]
fn the_waiting_queue_holds_at_most_eight_more() {
    let mut c = Core::new("en", 100);
    at(&mut c, 0.0);
    for i in 0..12 {
        pad(&mut c, &format!("P{i}"));
    }
    assert_eq!(c.toasts().len(), VISIBLE);
    assert_eq!(c.toasts.pending.len(), PENDING_MAX, "the ones past the limit are dropped");
}

#[test]
fn a_toast_leaves_after_four_seconds() {
    let mut c = Core::new("en", 100);
    at(&mut c, 0.0);
    pad(&mut c, "Pad");
    at(&mut c, 3.9);
    assert!(!c.expire_toasts(), "nothing changes before 4 s");
    assert_eq!(c.toasts().len(), 1);
    at(&mut c, 4.0);
    assert!(c.expire_toasts(), "the screen changes at 4 s");
    assert!(c.toasts().is_empty());
    assert!(!c.expire_toasts(), "and nothing more to do after that");
}

#[test]
fn a_queued_toast_gets_its_own_four_seconds_when_it_gets_a_slot() {
    let mut c = Core::new("en", 100);
    for (t, name) in [(0.0, "A"), (1.0, "B"), (2.0, "C"), (2.5, "D")] {
        at(&mut c, t);
        pad(&mut c, name);
    }
    at(&mut c, 4.0);
    c.expire_toasts();
    assert_eq!(names(&c), ["B", "C", "D"], "D got the slot of A at 4 s");
    at(&mut c, 5.0);
    c.expire_toasts();
    assert_eq!(names(&c), ["C", "D"], "B leaves at 5 s");
    at(&mut c, 6.0);
    c.expire_toasts();
    assert_eq!(names(&c), ["D"], "C leaves at 6 s; D keeps its own 4 s, to 8 s");
    at(&mut c, 7.9);
    assert!(!c.expire_toasts());
    assert_eq!(names(&c), ["D"]);
    at(&mut c, 8.0);
    assert!(c.expire_toasts());
    assert!(c.toasts().is_empty());
}

#[test]
fn the_same_event_within_two_seconds_is_dropped() {
    let mut c = Core::new("en", 100);
    at(&mut c, 0.0);
    pad(&mut c, "Pad");
    at(&mut c, 1.9);
    pad(&mut c, "Pad");
    assert_eq!(c.toasts().len(), 1, "a repeat within 2 s is dropped");
    at(&mut c, 2.0);
    pad(&mut c, "Pad");
    assert_eq!(c.toasts().len(), 2, "after 2 s the same event is accepted again");
}

#[test]
fn a_different_event_is_not_deduped() {
    let mut c = Core::new("en", 100);
    at(&mut c, 0.0);
    pad(&mut c, "Pad one");
    pad(&mut c, "Pad two");
    c.toast_pad(false, "Pad one", None);
    assert_eq!(c.toasts().len(), 3, "another name, or another kind, is another event");
}

#[test]
fn a_gamepad_toast_keeps_the_battery_only_for_a_connection() {
    let mut c = Core::new("en", 100);
    at(&mut c, 0.0);
    c.toast_pad(true, "Xbox", Some(64));
    c.toast_pad(false, "8BitDo", Some(10));
    let t = c.toasts();
    assert_eq!(t[0].kind, Kind::ControllerConnected);
    assert_eq!(t[0].battery, Some(64));
    assert_eq!(t[1].kind, Kind::ControllerDisconnected);
    assert_eq!(t[1].battery, None);
}

#[test]
fn a_bluetooth_device_that_is_not_a_controller_gets_a_toast_and_a_controller_does_not() {
    let mut c = Core::new("en", 100);
    at(&mut c, 0.0);
    c.apply_event(bt_device("00:00:00:00:00:01", "Headset", DeviceKind::Audio, true));
    c.apply_event(bt_device("00:00:00:00:00:02", "Pad", DeviceKind::Controller, true));
    c.apply_event(bt_device("00:00:00:00:00:03", "Keys", DeviceKind::Input, false));
    let kinds: Vec<Kind> = c.toasts().iter().map(|t| t.kind).collect();
    assert_eq!(kinds, [Kind::DeviceConnected, Kind::DeviceDisconnected], "the controller is left to the input layer");
    assert_eq!(names(&c), ["Headset", "Keys"]);
}

#[test]
fn the_first_network_read_sets_the_baseline_and_a_change_gives_a_toast() {
    let mut c = Core::new("en", 100);
    at(&mut c, 0.0);
    c.apply_event(net(true, "Casa 5G"));
    assert!(c.toasts().is_empty(), "the first read gives no toast");
    at(&mut c, 10.0);
    c.apply_event(net(false, ""));
    assert_eq!(c.toasts().last().map(|t| t.kind), Some(Kind::NetworkLost));
    assert_eq!(names(&c).last().map(String::as_str), Some("Casa 5G"), "the lost network keeps its name");
    at(&mut c, 20.0);
    c.apply_event(net(true, "Casa 5G"));
    assert_eq!(c.toasts().last().map(|t| t.kind), Some(Kind::NetworkConnected));
    at(&mut c, 21.0);
    c.apply_event(net(true, "Casa 5G"));
    assert_eq!(c.toasts().len(), 1, "a read with no change gives no toast (the connected one is still there)");
}

#[test]
fn an_output_change_gives_a_toast_with_the_output_name_and_the_first_read_does_not() {
    let mut c = Core::new("en", 100);
    at(&mut c, 0.0);
    c.apply_event(audio("hdmi"));
    assert!(c.toasts().is_empty(), "the first read is the baseline");
    at(&mut c, 1.0);
    c.apply_event(audio("hdmi"));
    assert!(c.toasts().is_empty(), "the same default is no change");
    c.apply_event(audio("fone"));
    let t = c.toasts();
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].kind, Kind::AudioOutput);
    assert_eq!(t[0].name, "Headset", "the output's description, the text is on screen");
}

#[test]
fn settings_saved_gives_its_toast() {
    let mut c = Core::new("en", 100);
    at(&mut c, 0.0);
    c.apply_event(Event::SettingsSaved);
    assert_eq!(c.toasts().iter().map(|t| t.kind).collect::<Vec<_>>(), [Kind::SettingsSaved]);
}

/// With the overlay up (item 16) Luna is in front of Moonlight, so the toasts show as on any screen.
#[test]
fn toasts_show_while_the_overlay_is_up_during_a_stream() {
    let mut c = Core::new("en", 100);
    at(&mut c, 0.0);
    c.playing = Some("Desktop".into());
    c.overlay_requested();
    pad(&mut c, "Pad");
    assert_eq!(c.toasts().iter().map(|t| t.kind).collect::<Vec<_>>(), [Kind::ControllerConnected]);
    c.apply(Action::Back); // Back to game: hidden again
    pad(&mut c, "Other");
    assert_eq!(c.toasts().len(), 1, "dropped while hidden");
}

#[test]
fn no_toast_is_raised_or_kept_during_a_stream() {
    let mut c = Core::new("en", 100);
    at(&mut c, 0.0);
    c.playing = Some("Desktop".into());
    pad(&mut c, "Pad");
    c.apply_event(bt_device("00:00:00:00:00:01", "Headset", DeviceKind::Audio, true));
    c.apply_event(audio("hdmi"));
    c.apply_event(audio("fone"));
    assert!(c.toasts().is_empty(), "dropped, not queued");
    c.playing = None;
    at(&mut c, 10.0);
    c.expire_toasts();
    assert!(c.toasts().is_empty(), "nothing shows up after the stream either");
}

#[test]
fn a_toast_takes_neither_focus_nor_input() {
    let mut plain = Core::new("en", 100);
    let mut with = Core::new("en", 100);
    at(&mut with, 0.0);
    for c in [&mut plain, &mut with] {
        c.apply(Action::TabNext);
    }
    let before = with.focus();
    pad(&mut with, "Pad");
    pad(&mut with, "Other");
    assert_eq!(with.focus(), before, "a toast arriving does not move the focus");
    assert_eq!(with.focus(), Focus::Tabs);
    // Input goes on as if the toasts were not there.
    assert_eq!(with.apply(Action::Down), plain.apply(Action::Down));
    assert_eq!(with.focus(), plain.focus());
    assert_eq!(with.apply(Action::Accept), plain.apply(Action::Accept));
    assert_eq!(with.toasts().len(), 2, "pressing keys does not take the toasts away");
}

#[test]
fn the_demo_knob_shows_three_toasts() {
    let mut c = Core::new("en", 100);
    c.demo_toasts();
    assert_eq!(c.toasts().len(), 3);
}
