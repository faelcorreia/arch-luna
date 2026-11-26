use crate::core::{AudioSnapshot, HdmiProfile, Sink, SinkKind};
use super::{plan, Memory, Step, DEFAULT_SINK};
use std::time::{Duration, Instant};

const SPEAKERS: &str = "speakers";
const HDMI: &str = "alsa_output.hdmi";
const BT: &str = "bluez_output.AA_BB_CC_DD_EE_FF.1";

fn sink(name: &str, kind: SinkKind) -> Sink {
    Sink { name: name.into(), description: name.into(), kind }
}

fn read(sinks: &[(&str, SinkKind)], default: &str) -> AudioSnapshot {
    AudioSnapshot {
        sinks: sinks.iter().map(|(n, k)| sink(n, *k)).collect(),
        default: Some(default.into()),
        volume: 100,
        muted: false,
        profiles: Vec::new(),
    }
}

fn mute_and_volume(name: &str) -> [Step; 2] {
    [Step::Mute { sink: name.into(), muted: false }, Step::Volume { sink: name.into(), percent: 100 }]
}

#[test]
fn the_first_read_treats_every_sink_as_new() {
    let mut mem = Memory::default();
    let r = read(&[(SPEAKERS, SinkKind::Other)], SPEAKERS);
    let steps = plan(&r, "", &mut mem, Instant::now());
    assert_eq!(steps, mute_and_volume(SPEAKERS).to_vec());
    // The second read has nothing new.
    assert!(plan(&r, "", &mut mem, Instant::now()).is_empty());
}

#[test]
fn a_new_hdmi_output_becomes_the_default_when_nothing_was_chosen() {
    let mut mem = Memory::default();
    let now = Instant::now();
    plan(&read(&[(SPEAKERS, SinkKind::Other)], SPEAKERS), "", &mut mem, now);
    let r = read(&[(SPEAKERS, SinkKind::Other), (HDMI, SinkKind::Hdmi)], SPEAKERS);
    let steps = plan(&r, "", &mut mem, now);
    let [mute, vol] = mute_and_volume(HDMI);
    assert_eq!(steps, vec![mute, vol, Step::SetDefault(HDMI.into())]);
}

#[test]
fn a_chosen_output_beats_the_hdmi_rule() {
    let mut mem = Memory::default();
    let now = Instant::now();
    plan(&read(&[(SPEAKERS, SinkKind::Other)], SPEAKERS), SPEAKERS, &mut mem, now);
    let r = read(&[(SPEAKERS, SinkKind::Other), (HDMI, SinkKind::Hdmi)], SPEAKERS);
    let steps = plan(&r, SPEAKERS, &mut mem, now);
    assert!(!steps.contains(&Step::SetDefault(HDMI.into())), "{steps:?}");
    assert_eq!(steps, mute_and_volume(HDMI).to_vec(), "the new output is unmuted and at 100% anyway");
}

#[test]
fn the_chosen_output_is_the_default_when_it_is_not() {
    let mut mem = Memory::default();
    let r = read(&[(SPEAKERS, SinkKind::Other), (HDMI, SinkKind::Hdmi)], HDMI);
    let steps = plan(&r, SPEAKERS, &mut mem, Instant::now());
    assert!(steps.contains(&Step::SetDefault(SPEAKERS.into())), "{steps:?}");
}

#[test]
fn a_card_with_no_profile_gets_its_first_hdmi_profile_once() {
    let mut mem = Memory::default();
    let mut r = read(&[(SPEAKERS, SinkKind::Other)], SPEAKERS);
    let profile = |p: &str, off: bool| HdmiProfile {
        card: "card1".into(),
        profile: p.into(),
        description: p.into(),
        active: false,
        off,
    };
    r.profiles = vec![profile("output:hdmi-stereo", true), profile("output:hdmi-stereo-extra1", true)];
    let steps = plan(&r, "", &mut mem, Instant::now());
    let set: Vec<&Step> = steps.iter().filter(|s| matches!(s, Step::SetProfile { .. })).collect();
    assert_eq!(set, vec![&Step::SetProfile { card: "card1".into(), profile: "output:hdmi-stereo".into() }]);
    // A card with a profile on is left alone.
    r.profiles = vec![profile("output:hdmi-stereo", false)];
    assert!(!plan(&r, "", &mut mem, Instant::now()).iter().any(|s| matches!(s, Step::SetProfile { .. })));
}

#[test]
fn a_bluetooth_output_asked_for_becomes_the_default_and_the_chosen_one_waits() {
    let mut mem = Memory::default();
    let now = Instant::now();
    plan(&read(&[(SPEAKERS, SinkKind::Other)], SPEAKERS), SPEAKERS, &mut mem, now);
    mem.prefer_bluetooth("AA:BB:CC:DD:EE:FF", now + Duration::from_secs(30));
    let r = read(&[(SPEAKERS, SinkKind::Other), (BT, SinkKind::Bluetooth)], SPEAKERS);
    let steps = plan(&r, SPEAKERS, &mut mem, now);
    assert!(steps.contains(&Step::SetDefault(BT.into())), "{steps:?}");
    // Next read: the Bluetooth output stays the default; the chosen one is not forced back.
    let r = read(&[(SPEAKERS, SinkKind::Other), (BT, SinkKind::Bluetooth)], BT);
    assert!(!plan(&r, SPEAKERS, &mut mem, now).iter().any(|s| matches!(s, Step::SetDefault(_))));
    // It goes away: the chosen output is back.
    let r = read(&[(SPEAKERS, SinkKind::Other)], SPEAKERS);
    plan(&r, SPEAKERS, &mut mem, now);
    let r = read(&[(SPEAKERS, SinkKind::Other)], BT);
    assert!(plan(&r, SPEAKERS, &mut mem, now).contains(&Step::SetDefault(SPEAKERS.into())));
}

#[test]
fn a_bluetooth_request_gives_up_after_its_deadline() {
    let mut mem = Memory::default();
    let now = Instant::now();
    plan(&read(&[(SPEAKERS, SinkKind::Other)], SPEAKERS), "", &mut mem, now);
    mem.prefer_bluetooth("AA:BB:CC:DD:EE:FF", now + Duration::from_secs(5));
    let later = now + Duration::from_secs(6);
    let r = read(&[(SPEAKERS, SinkKind::Other)], SPEAKERS);
    plan(&r, "", &mut mem, later);
    assert!(mem.prefer.is_none(), "the request is dropped after its deadline");
}

#[test]
fn forgetting_the_override_restores_the_chosen_output() {
    let mut mem = Memory::default();
    let now = Instant::now();
    plan(&read(&[(SPEAKERS, SinkKind::Other)], SPEAKERS), SPEAKERS, &mut mem, now);
    mem.prefer_bluetooth("AA:BB:CC:DD:EE:FF", now + Duration::from_secs(30));
    plan(&read(&[(SPEAKERS, SinkKind::Other), (BT, SinkKind::Bluetooth)], SPEAKERS), SPEAKERS, &mut mem, now);
    mem.forget_override();
    let r = read(&[(SPEAKERS, SinkKind::Other), (BT, SinkKind::Bluetooth)], BT);
    assert!(plan(&r, SPEAKERS, &mut mem, now).contains(&Step::SetDefault(SPEAKERS.into())));
}

#[test]
fn the_default_alias_is_what_volume_and_mute_use() {
    assert_eq!(DEFAULT_SINK, "@DEFAULT_SINK@");
}
