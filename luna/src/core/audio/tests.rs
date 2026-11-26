use super::super::types::{Action, AudioSnapshot, Event, Focus, HdmiProfile, Request, Sink, SinkKind};
use super::super::Core;
use super::{Row, VOLUME_MAX};

fn sink(name: &str, kind: SinkKind) -> Sink {
    Sink { name: name.into(), description: name.to_uppercase(), kind }
}

fn hdmi_profile(active: bool) -> HdmiProfile {
    HdmiProfile {
        card: "card0".into(),
        profile: "output:hdmi-stereo".into(),
        description: "Digital Stereo (HDMI)".into(),
        active,
        off: !active,
    }
}

fn snapshot(default: &str, kind: SinkKind) -> AudioSnapshot {
    AudioSnapshot {
        sinks: vec![sink("speakers", SinkKind::Other), sink("hdmi", SinkKind::Hdmi), sink("bt", kind)],
        default: Some(default.into()),
        volume: 100,
        muted: false,
        profiles: vec![hdmi_profile(false)],
    }
}

/// The Audio screen, opened from Settings row 6 (the read is asked for at once).
fn on_audio(snap: AudioSnapshot) -> Core {
    let mut c = Core::new("en", 100);
    c.apply(Action::TabNext);
    for _ in 0..=6 {
        c.apply(Action::Down);
    }
    assert_eq!(c.apply(Action::Accept), vec![Request::AudioRefresh]);
    c.apply_event(Event::Audio(snap));
    c
}

fn focus_row(c: &mut Core, row: &Row) {
    let idx = c.audio().rows().iter().position(|r| r == row).expect("row on screen");
    while c.audio().focus() < idx {
        c.apply(Action::Down);
    }
    while c.audio().focus() > idx {
        c.apply(Action::Up);
    }
}

#[test]
fn rows_list_outputs_then_controls() {
    let c = on_audio(snapshot("speakers", SinkKind::Other));
    assert_eq!(
        c.audio().rows(),
        vec![Row::Sink(0), Row::Sink(1), Row::Sink(2), Row::Profile, Row::Volume, Row::Mute, Row::Test]
    );
}

#[test]
fn back_to_hdmi_only_on_a_bluetooth_output_with_hdmi() {
    let c = on_audio(snapshot("bt", SinkKind::Bluetooth));
    assert!(c.audio().rows().contains(&Row::BackToHdmi));
    let c = on_audio(snapshot("speakers", SinkKind::Other));
    assert!(!c.audio().rows().contains(&Row::BackToHdmi));
}

#[test]
fn volume_moves_by_steps_and_stays_between_0_and_150() {
    let mut c = on_audio(snapshot("speakers", SinkKind::Other));
    focus_row(&mut c, &Row::Volume);
    assert_eq!(c.apply(Action::Right), vec![Request::AudioSetVolume(110)]);
    for _ in 0..10 {
        c.apply(Action::Right);
    }
    assert_eq!(c.audio().snapshot().volume, VOLUME_MAX);
    for _ in 0..30 {
        c.apply(Action::Left);
    }
    assert_eq!(c.audio().snapshot().volume, 0);
    // Accept on the volume row does nothing.
    assert!(c.apply(Action::Accept).is_empty());
}

#[test]
fn left_and_right_do_nothing_off_the_volume_row() {
    let mut c = on_audio(snapshot("speakers", SinkKind::Other));
    focus_row(&mut c, &Row::Test);
    assert!(c.apply(Action::Right).is_empty());
    assert_eq!(c.audio().snapshot().volume, 100);
}

#[test]
fn choosing_an_output_saves_the_preference_and_sets_it() {
    let mut c = on_audio(snapshot("speakers", SinkKind::Other));
    focus_row(&mut c, &Row::Sink(1));
    let reqs = c.apply(Action::Accept);
    assert_eq!(c.audio().sink_pref(), "hdmi");
    assert_eq!(reqs.last(), Some(&Request::AudioSetSink { name: "hdmi".into() }));
    assert!(matches!(&reqs[0], Request::SavePrefs { audio_sink, .. } if audio_sink == "hdmi"));
}

#[test]
fn back_to_hdmi_chooses_the_hdmi_output() {
    let mut c = on_audio(snapshot("bt", SinkKind::Bluetooth));
    focus_row(&mut c, &Row::BackToHdmi);
    let reqs = c.apply(Action::Accept);
    assert_eq!(reqs.last(), Some(&Request::AudioSetSink { name: "hdmi".into() }));
    assert_eq!(c.audio().sink_pref(), "hdmi");
}

#[test]
fn mute_test_and_profile_send_their_requests() {
    let mut c = on_audio(snapshot("speakers", SinkKind::Other));
    focus_row(&mut c, &Row::Mute);
    assert_eq!(c.apply(Action::Accept), vec![Request::AudioSetMute(true)]);
    assert!(c.audio().snapshot().muted);
    focus_row(&mut c, &Row::Test);
    assert_eq!(c.apply(Action::Accept), vec![Request::AudioTestSound]);
    focus_row(&mut c, &Row::Profile);
    assert_eq!(
        c.apply(Action::Accept),
        vec![Request::AudioSetProfile { card: "card0".into(), profile: "output:hdmi-stereo".into() }]
    );
}

#[test]
fn back_returns_to_the_settings_row_and_a_failure_is_shown_until_a_success() {
    let mut c = on_audio(snapshot("speakers", SinkKind::Other));
    c.apply_event(Event::AudioResult { ok: false });
    assert!(c.audio().failed());
    c.apply_event(Event::AudioResult { ok: true });
    assert!(!c.audio().failed());
    c.apply(Action::Back);
    assert!(!c.audio().is_open());
    assert_eq!(c.focus(), Focus::Item(6));
}
