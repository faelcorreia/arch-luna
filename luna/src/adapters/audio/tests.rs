use super::fake::Fake;
use super::policy::{Step, DEFAULT_SINK};
use super::serve;
use crate::core::{AudioSnapshot, Event, HdmiProfile, Request, Sink, SinkKind};
use std::sync::mpsc;

const SPEAKERS: &str = "speakers";
const HDMI: &str = "alsa_output.hdmi";
const BT: &str = "bluez_output.AA_BB_CC_DD_EE_FF.1";

fn sink(name: &str, kind: SinkKind) -> Sink {
    Sink { name: name.into(), description: name.into(), kind }
}

fn room(default: &str) -> AudioSnapshot {
    AudioSnapshot {
        sinks: vec![sink(SPEAKERS, SinkKind::Other), sink(HDMI, SinkKind::Hdmi)],
        default: Some(default.into()),
        volume: 80,
        muted: true,
        profiles: vec![HdmiProfile {
            card: "card1".into(),
            profile: "output:hdmi-stereo".into(),
            description: "Digital Stereo (HDMI)".into(),
            active: false,
            off: false,
        }],
    }
}

/// Runs the loop on the requests, with the channel closed after them, and returns the events it sent.
fn run(fake: &mut Fake, pref: &str, requests: Vec<Request>) -> Vec<Event> {
    let (req_tx, req_rx) = mpsc::channel();
    let (ev_tx, ev_rx) = mpsc::channel();
    for r in requests {
        req_tx.send(r).unwrap();
    }
    drop(req_tx);
    serve(fake, pref.to_string(), &req_rx, &ev_tx);
    drop(ev_tx);
    ev_rx.try_iter().collect()
}

fn last_audio(events: &[Event]) -> AudioSnapshot {
    events
        .iter()
        .rev()
        .find_map(|e| match e {
            Event::Audio(s) => Some(s.clone()),
            _ => None,
        })
        .expect("an Audio event")
}

#[test]
fn a_new_hdmi_output_becomes_the_default_when_nothing_was_chosen() {
    let mut fake = Fake::new(room(SPEAKERS));
    let events = run(&mut fake, "", vec![]);
    assert_eq!(last_audio(&events).default.as_deref(), Some(HDMI));
    assert!(fake.applied.contains(&Step::SetDefault(HDMI.into())));
}

#[test]
fn the_chosen_output_is_the_default_at_start() {
    let mut fake = Fake::new(room(HDMI));
    let events = run(&mut fake, SPEAKERS, vec![]);
    assert_eq!(last_audio(&events).default.as_deref(), Some(SPEAKERS));
}

#[test]
fn choosing_an_output_sets_it_unmuted_confirms_with_the_sound_and_says_config_is_dirty() {
    let mut fake = Fake::new(room(HDMI));
    fake.snap.muted = true;
    let events = run(&mut fake, "", vec![Request::AudioSetSink { name: SPEAKERS.into() }]);
    assert_eq!(fake.chimes, 1);
    assert!(events.contains(&Event::AudioResult { ok: true }));
    assert!(events.contains(&Event::ConfigDirty));
    let snap = last_audio(&events);
    assert_eq!((snap.default.as_deref(), snap.muted), (Some(SPEAKERS), false));
}

#[test]
fn a_refused_choice_is_a_failed_result_and_no_sound_or_dirty_config() {
    let mut fake = Fake::new(room(HDMI));
    fake.fail_apply = true;
    let events = run(&mut fake, "", vec![Request::AudioSetSink { name: SPEAKERS.into() }]);
    assert!(events.contains(&Event::AudioResult { ok: false }));
    assert!(!events.contains(&Event::ConfigDirty));
    assert_eq!(fake.chimes, 0);
}

#[test]
fn the_test_sound_reports_whether_it_played() {
    let mut fake = Fake::new(room(SPEAKERS));
    let events = run(&mut fake, SPEAKERS, vec![Request::AudioTestSound]);
    assert_eq!(fake.chimes, 1);
    assert_eq!(events.last(), Some(&Event::AudioResult { ok: true }));
    fake.fail_chime = true;
    let events = run(&mut fake, SPEAKERS, vec![Request::AudioTestSound]);
    assert_eq!(events.last(), Some(&Event::AudioResult { ok: false }));
}

#[test]
fn volume_and_mute_act_on_the_default_output() {
    let mut fake = Fake::new(room(SPEAKERS));
    let events = run(&mut fake, SPEAKERS, vec![Request::AudioSetVolume(150), Request::AudioSetMute(false)]);
    let snap = last_audio(&events);
    assert_eq!((snap.volume, snap.muted), (150, false));
    assert!(fake.applied.contains(&Step::Volume { sink: DEFAULT_SINK.into(), percent: 150 }));
}

#[test]
fn an_hdmi_profile_request_turns_the_profile_on() {
    let mut fake = Fake::new(room(SPEAKERS));
    let req = Request::AudioSetProfile { card: "card1".into(), profile: "output:hdmi-stereo".into() };
    let events = run(&mut fake, SPEAKERS, vec![req]);
    assert!(last_audio(&events).profiles[0].active);
    assert!(events.contains(&Event::AudioResult { ok: true }));
}

#[test]
fn a_bluetooth_headset_asked_for_becomes_the_output_until_one_is_chosen() {
    let mut snap = room(SPEAKERS);
    snap.sinks.push(sink(BT, SinkKind::Bluetooth));
    let mut fake = Fake::new(snap);
    let events = run(
        &mut fake,
        SPEAKERS,
        vec![Request::PreferAudioSink { address: "AA:BB:CC:DD:EE:FF".into() }],
    );
    assert_eq!(last_audio(&events).default.as_deref(), Some(BT));
    // The user's choice takes over again.
    let events = run(&mut fake, SPEAKERS, vec![Request::AudioSetSink { name: SPEAKERS.into() }]);
    assert_eq!(last_audio(&events).default.as_deref(), Some(SPEAKERS));
}

#[test]
fn a_failed_read_sends_an_empty_state_and_changes_nothing() {
    let mut fake = Fake::new(room(SPEAKERS));
    fake.fail_read = true;
    let events = run(&mut fake, SPEAKERS, vec![]);
    assert_eq!(events, vec![Event::Audio(AudioSnapshot::default())]);
    assert!(fake.applied.is_empty());
}
