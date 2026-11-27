use super::*;
use crate::core::types::{BtDevice, BtOp, BtSnapshot, DeviceKind, Event, Focus, PromptKind, Request, Tab};

fn dev(address: &str, name: &str, kind: DeviceKind) -> BtDevice {
    BtDevice {
        address: address.into(),
        name: name.into(),
        kind,
        paired: false,
        trusted: false,
        connected: false,
        battery: None,
        rssi: None,
    }
}

fn snap(devices: Vec<BtDevice>) -> BtSnapshot {
    BtSnapshot { adapter: true, powered: true, discovering: false, devices }
}

/// Settings with the Bluetooth row opened, and the given snapshot read.
fn on_bluetooth(devices: Vec<BtDevice>) -> Core {
    let mut c = Core::new("en", 100);
    c.apply(Action::TabNext);
    c.apply(Action::Down);
    for _ in 0..4 {
        c.apply(Action::Down);
    }
    c.apply_event(Event::Bluetooth(snap(devices)));
    c.apply(Action::Accept);
    c
}

/// Focus on the first row that holds this address.
fn focus_on(c: &mut Core, address: &str) {
    let rows = c.bt().rows();
    let row = rows
        .iter()
        .position(|r| matches!(r, Row::Device(i) if c.bt().snapshot().devices[*i].address == address))
        .expect("device in the list");
    c.bt.focus = row;
}

fn sample() -> Vec<BtDevice> {
    let mut pad = dev("00:00:00:00:00:01", "Xbox", DeviceKind::Controller);
    pad.paired = true;
    pad.trusted = true;
    let mut fone = dev("00:00:00:00:00:02", "Fone", DeviceKind::Audio);
    fone.rssi = Some(-70);
    let mut near = dev("00:00:00:00:00:03", "Caixa", DeviceKind::Audio);
    near.rssi = Some(-40);
    let unnamed = dev("00:00:00:00:00:04", "", DeviceKind::Other);
    vec![fone, near, unnamed, pad]
}

#[test]
fn list_groups_by_type_and_puts_connected_then_paired_then_new() {
    let mut pad = dev("00:00:00:00:00:01", "Xbox", DeviceKind::Controller);
    pad.paired = true;
    let mut audio = dev("00:00:00:00:00:02", "Fone", DeviceKind::Audio);
    audio.connected = true;
    audio.paired = true;
    let mut weak = dev("00:00:00:00:00:03", "Caixa", DeviceKind::Audio);
    weak.rssi = Some(-80);
    let mut strong = dev("00:00:00:00:00:04", "Speaker", DeviceKind::Audio);
    strong.rssi = Some(-40);
    let c = on_bluetooth(vec![weak, strong, audio, pad]);
    let rows = c.bt().rows();
    let names: Vec<String> = rows
        .iter()
        .map(|r| match r {
            Row::Header(k) => format!("#{}", k.code()),
            Row::Device(i) => c.bt().snapshot().devices[*i].name.clone(),
            Row::Search => "search".into(),
            Row::ShowUnnamed => "unnamed".into(),
        })
        .collect();
    assert_eq!(names, ["#0", "Xbox", "#1", "Fone", "Speaker", "Caixa", "search", "unnamed"]);
}

#[test]
fn unnamed_new_devices_are_hidden_until_the_option_shows_them() {
    let mut c = on_bluetooth(sample());
    let count = |c: &Core| c.bt().rows().iter().filter(|r| matches!(r, Row::Device(_))).count();
    assert_eq!(count(&c), 3, "the unnamed new device is hidden");
    focus_on(&mut c, "00:00:00:00:00:01");
    let rows = c.bt().rows();
    let show = rows.iter().position(|r| *r == Row::ShowUnnamed).unwrap();
    c.bt.focus = show;
    c.apply(Action::Accept);
    assert!(c.bt().show_unnamed());
    assert_eq!(count(&c), 4);
}

#[test]
fn without_an_adapter_the_list_is_empty_and_quiet() {
    let mut c = Core::new("en", 100);
    c.apply(Action::TabNext);
    c.apply(Action::Down);
    for _ in 0..4 {
        c.apply(Action::Down);
    }
    let reqs = c.apply_event(Event::Bluetooth(BtSnapshot::default()));
    assert!(reqs.is_empty());
    c.apply(Action::Accept);
    assert!(c.bt().rows().is_empty());
    assert!(c.apply(Action::Accept).is_empty(), "nothing to choose");
    assert!(c.apply(Action::Down).is_empty());
    c.apply(Action::Back);
    assert_eq!(c.tab(), Tab::Settings, "Back goes to Settings");
    assert_eq!(c.focus(), Focus::Item(4));
}

#[test]
fn search_row_asks_the_owner_to_start_and_stop() {
    let mut c = on_bluetooth(sample());
    let rows = c.bt().rows();
    c.bt.focus = rows.iter().position(|r| *r == Row::Search).unwrap();
    assert_eq!(c.apply(Action::Accept), vec![Request::BtScan(true)]);
    let mut running = snap(sample());
    running.discovering = true;
    c.apply_event(Event::Bluetooth(running));
    c.bt.focus = c.bt().rows().iter().position(|r| *r == Row::Search).unwrap();
    assert_eq!(c.apply(Action::Accept), vec![Request::BtScan(false)]);
}

#[test]
fn a_new_device_pairs_and_a_failed_pairing_is_kept_for_the_screen() {
    let mut c = on_bluetooth(sample());
    focus_on(&mut c, "00:00:00:00:00:02");
    c.apply(Action::Accept);
    assert_eq!(c.bt().actions("00:00:00:00:00:02"), vec![DeviceAction::Pair]);
    let reqs = c.apply(Action::Accept);
    assert_eq!(reqs, vec![Request::BtPair { address: "00:00:00:00:00:02".into() }]);
    assert_eq!(c.bt().busy(), Some(("00:00:00:00:00:02", BtOp::Pair)));
    assert!(c.apply(Action::Accept).is_empty(), "no second operation while one runs");
    c.apply_event(Event::BtOpResult { address: "00:00:00:00:00:02".into(), op: BtOp::Pair, ok: false });
    assert_eq!(c.bt().busy(), None);
    assert_eq!(c.bt().failed(), Some(("00:00:00:00:00:02", BtOp::Pair)));
    assert_eq!(c.bt().view(), &View::Detail("00:00:00:00:00:02".into()));
}

#[test]
fn a_paired_device_connects_and_forget_asks_first() {
    let mut c = on_bluetooth(sample());
    focus_on(&mut c, "00:00:00:00:00:01");
    c.apply(Action::Accept);
    assert_eq!(c.bt().actions("00:00:00:00:00:01"), vec![DeviceAction::Connect, DeviceAction::Forget]);
    assert_eq!(c.apply(Action::Accept), vec![Request::BtConnect { address: "00:00:00:00:00:01".into() }]);
    c.apply_event(Event::BtOpResult { address: "00:00:00:00:00:01".into(), op: BtOp::Connect, ok: true });
    // Forget is the second action; it opens the question, which defaults to no.
    c.apply(Action::Down);
    assert!(c.apply(Action::Accept).is_empty(), "Forget opens the question");
    assert_eq!(c.bt().focus(), 1, "the question defaults to no");
    assert_eq!(c.bt().view(), &View::ConfirmForget("00:00:00:00:00:01".into()));
    c.apply(Action::Left);
    let reqs = c.apply(Action::Accept);
    assert_eq!(reqs, vec![Request::BtForget { address: "00:00:00:00:00:01".into() }]);
    c.apply_event(Event::BtOpResult { address: "00:00:00:00:00:01".into(), op: BtOp::Forget, ok: true });
    assert_eq!(c.bt().view(), &View::List, "a forgotten device leaves its screen");
}

#[test]
fn a_device_that_vanishes_from_the_read_leaves_its_screen() {
    let mut c = on_bluetooth(sample());
    focus_on(&mut c, "00:00:00:00:00:01");
    c.apply(Action::Accept);
    c.apply_event(Event::Bluetooth(snap(vec![])));
    assert_eq!(c.bt().view(), &View::List);
}

#[test]
fn an_audio_device_connecting_asks_for_the_audio_sink_and_records_the_transition() {
    let mut c = on_bluetooth(sample());
    let reqs = c.apply_event(Event::BtConnection {
        address: "00:00:00:00:00:02".into(),
        name: "Fone".into(),
        kind: DeviceKind::Audio,
        connected: true,
    });
    assert_eq!(reqs, vec![Request::PreferAudioSink { address: "00:00:00:00:00:02".into() }]);
    let t = c.bt().last_transition().expect("transition");
    assert!(t.connected);
    let reqs = c.apply_event(Event::BtConnection {
        address: "00:00:00:00:00:01".into(),
        name: "Xbox".into(),
        kind: DeviceKind::Controller,
        connected: false,
    });
    assert!(reqs.is_empty(), "only audio becomes the output");
    assert!(!c.bt().last_transition().unwrap().connected);
}

#[test]
fn a_confirmation_is_answered_once_with_a_or_b() {
    let mut c = on_bluetooth(sample());
    c.apply_event(Event::BtPrompt { address: "00:00:00:00:00:02".into(), code: "123456".into(), kind: PromptKind::Confirm });
    assert!(c.bt_prompt_open());
    assert_eq!(c.apply(Action::Accept), vec![Request::BtReply { accept: true }]);
    assert!(c.apply(Action::Back).is_empty(), "one answer only");
    assert!(c.bt_prompt_open() == false, "an answered prompt no longer takes the controls");
}

#[test]
fn a_code_typed_on_the_device_is_done_with_a_and_rejected_with_b() {
    let mut c = on_bluetooth(sample());
    c.apply_event(Event::BtPrompt { address: "00:00:00:00:00:05".into(), code: "482913".into(), kind: PromptKind::Type });
    assert_eq!(c.apply(Action::Accept), vec![Request::BtReply { accept: true }], "A: the code was typed");
    assert!(c.apply(Action::Back).is_empty(), "one answer only");
    c.apply_event(Event::BtOpResult { address: "00:00:00:00:00:05".into(), op: BtOp::Pair, ok: false });
    c.apply_event(Event::BtPrompt { address: "00:00:00:00:00:05".into(), code: "482913".into(), kind: PromptKind::Type });
    assert_eq!(c.apply(Action::Back), vec![Request::BtReply { accept: false }], "B: rejected");
}

#[test]
fn a_passkey_typed_on_the_device_is_cancelled_with_b() {
    let mut c = on_bluetooth(sample());
    c.apply_event(Event::BtPrompt { address: "00:00:00:00:00:02".into(), code: "000123".into(), kind: PromptKind::Show });
    assert!(c.apply(Action::Accept).is_empty(), "A does nothing for a passkey typed on the device");
    assert_eq!(
        c.apply(Action::Back),
        vec![Request::BtCancelPair { address: "00:00:00:00:00:02".into() }]
    );
}

/// While a stream runs and Luna is hidden, a prompt that came up unseen (a pairing a nearby device started) takes
/// no input: the player's A is not an answer. With the overlay up, the same prompt is answered as usual.
#[test]
fn a_prompt_takes_no_input_while_a_stream_hides_luna_and_answers_once_the_overlay_is_up() {
    let mut c = on_bluetooth(sample());
    c.apply_event(Event::BtPrompt { address: "00:00:00:00:00:02".into(), code: "123456".into(), kind: PromptKind::Confirm });
    c.playing = Some("Desktop".into());
    assert!(c.luna_hidden());
    let answers = |reqs: Vec<Request>| reqs.iter().any(|r| matches!(r, Request::BtReply { .. }));
    assert!(!answers(c.apply(Action::Accept)), "A does not answer the hidden prompt");
    assert!(!answers(c.apply(Action::Back)), "B does not answer it either");
    assert!(c.bt_prompt_open(), "the prompt still waits, unanswered");
    c.overlay_requested();
    assert!(!c.luna_hidden());
    assert_eq!(c.apply(Action::Accept), vec![Request::BtReply { accept: true }], "with the overlay up, A answers");
}

#[test]
fn settings_row_four_opens_the_list_and_asks_for_a_read() {
    let mut c = Core::new("en", 100);
    c.apply(Action::TabNext);
    c.apply(Action::Down);
    for _ in 0..4 {
        c.apply(Action::Down);
    }
    assert_eq!(c.apply(Action::Accept), vec![Request::BtRefresh]);
    assert!(c.bt_open());
    c.apply(Action::Back);
    assert!(!c.bt_open());
    assert_eq!(c.focus(), Focus::Item(4));
}
