//! Pure parse of `pactl -f json` (`list sinks`, `list cards`, `info`) into the snapshot the owner sends. The
//! fixtures are in `audio/fixtures/` (a PipeWire-pulse session with an analog card, an HDMI card that has its profile
//! off, and a Bluetooth headset).

use crate::core::{AudioSnapshot, HdmiProfile, Sink, SinkKind};
use serde_json::Value;

/// The snapshot from the three JSON texts. Missing optional fields take a neutral value; malformed JSON is an error.
pub fn snapshot(sinks: &str, cards: &str, info: &str) -> Result<AudioSnapshot, String> {
    let sinks = parse("sinks", sinks)?;
    let cards = parse("cards", cards)?;
    let info = parse("info", info)?;
    let default = info["default_sink_name"].as_str().filter(|s| !s.is_empty()).map(str::to_string);
    let mut out = AudioSnapshot { default: default.clone(), ..AudioSnapshot::default() };
    for s in items(&sinks) {
        let name = text(&s["name"]);
        if name.is_empty() {
            continue;
        }
        if default.as_deref() == Some(name.as_str()) {
            out.volume = volume_percent(&s["volume"]);
            out.muted = s["mute"].as_bool().unwrap_or(false);
        }
        out.sinks.push(Sink { kind: kind_of(&name), description: text(&s["description"]), name });
    }
    for c in items(&cards) {
        let card = text(&c["name"]);
        let active = text(&c["active_profile"]);
        let off = active == "off";
        let Some(profiles) = c["profiles"].as_object() else { continue };
        for (key, p) in profiles {
            if !key.starts_with("output:hdmi") || !available(&p["available"]) {
                continue;
            }
            out.profiles.push(HdmiProfile {
                card: card.clone(),
                profile: key.clone(),
                description: text(&p["description"]),
                active: *key == active,
                off,
            });
        }
    }
    Ok(out)
}

fn parse(what: &str, text: &str) -> Result<Value, String> {
    serde_json::from_str(text).map_err(|e| format!("pactl {what}: {e}"))
}

fn items(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

/// HDMI by name (the PulseAudio sink of an HDMI profile says `hdmi`), Bluetooth by its `bluez` name, else other.
fn kind_of(name: &str) -> SinkKind {
    let lower = name.to_lowercase();
    if lower.contains("hdmi") {
        SinkKind::Hdmi
    } else if lower.starts_with("bluez") {
        SinkKind::Bluetooth
    } else {
        SinkKind::Other
    }
}

/// The percent of the first channel: `"64%"` gives 64.
fn volume_percent(volume: &Value) -> u32 {
    let first = volume.as_object().and_then(|m| m.values().next());
    first.and_then(|c| c["value_percent"].as_str()).and_then(|p| p.trim_end_matches('%').trim().parse().ok()).unwrap_or(0)
}

/// `available` is a bool in some PulseAudio versions and 0/1 or yes/no in others; `unknown` counts as available.
fn available(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_u64().is_some_and(|n| n != 0),
        Value::String(s) => !matches!(s.as_str(), "no" | "0" | "false"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SINKS: &str = include_str!("fixtures/sinks.json");
    const CARDS: &str = include_str!("fixtures/cards.json");
    const INFO: &str = include_str!("fixtures/info.json");

    #[test]
    fn sinks_have_names_kinds_and_descriptions() {
        let s = snapshot(SINKS, CARDS, INFO).unwrap();
        let kinds: Vec<(SinkKind, &str)> = s.sinks.iter().map(|x| (x.kind, x.description.as_str())).collect();
        assert_eq!(
            kinds,
            vec![
                (SinkKind::Other, "Built-in Audio Analog Stereo"),
                (SinkKind::Hdmi, "Navi 31 HDMI/DP Audio Digital Stereo (HDMI 2)"),
                (SinkKind::Bluetooth, "Fone Sony"),
            ]
        );
    }

    #[test]
    fn default_sink_gives_volume_and_mute() {
        let s = snapshot(SINKS, CARDS, INFO).unwrap();
        assert_eq!(s.default.as_deref(), Some("alsa_output.pci-0000_00_1f.3.analog-stereo"));
        assert_eq!((s.volume, s.muted), (64, false));
        // The HDMI sink is muted, but it is not the default, so it does not count.
        let hdmi_default = INFO.replace("alsa_output.pci-0000_00_1f.3.analog-stereo", "alsa_output.pci-0000_01_00.1.hdmi-stereo");
        let s = snapshot(SINKS, CARDS, &hdmi_default).unwrap();
        assert_eq!((s.volume, s.muted), (100, true));
    }

    #[test]
    fn hdmi_profiles_are_the_available_ones_and_know_the_off_card() {
        let s = snapshot(SINKS, CARDS, INFO).unwrap();
        // card 0's HDMI profile is unavailable (not listed); card 1's unavailable surround is not listed either.
        let got: Vec<(&str, &str, bool, bool)> =
            s.profiles.iter().map(|p| (p.card.as_str(), p.profile.as_str(), p.active, p.off)).collect();
        assert_eq!(
            got,
            vec![
                ("alsa_card.pci-0000_01_00.1", "output:hdmi-stereo", false, true),
                ("alsa_card.pci-0000_01_00.1", "output:hdmi-stereo-extra1", false, true),
            ]
        );
        assert_eq!(s.profiles[0].description, "Digital Stereo (HDMI) Output");
    }

    #[test]
    fn an_active_hdmi_profile_is_marked_and_its_card_is_not_off() {
        let cards = CARDS.replace("\"active_profile\": \"off\"", "\"active_profile\": \"output:hdmi-stereo\"");
        let s = snapshot(SINKS, &cards, INFO).unwrap();
        let hdmi = s.profiles.iter().find(|p| p.profile == "output:hdmi-stereo").unwrap();
        assert!(hdmi.active && !hdmi.off);
    }

    #[test]
    fn no_default_and_no_sinks_is_an_empty_snapshot() {
        let s = snapshot("[]", "[]", "{}").unwrap();
        assert_eq!(s, AudioSnapshot::default());
    }

    #[test]
    fn malformed_json_is_an_error() {
        assert!(snapshot("[", CARDS, INFO).unwrap_err().contains("pactl sinks"));
        assert!(snapshot(SINKS, "nope", INFO).unwrap_err().contains("pactl cards"));
    }

    #[test]
    fn available_reads_every_spelling() {
        assert!(available(&Value::Bool(true)));
        assert!(!available(&Value::Bool(false)));
        assert!(available(&serde_json::json!(1)));
        assert!(!available(&serde_json::json!(0)));
        assert!(available(&serde_json::json!("unknown")));
        assert!(!available(&serde_json::json!("no")));
        assert!(!available(&Value::Null));
    }
}
