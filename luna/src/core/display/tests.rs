use super::super::types::{Action, DisplayMode, DisplayOutput as Output, DisplaySnapshot, Event, Request};
use super::super::Core;
use super::Row;

fn output(name: &str, connected: bool) -> Output {
    Output { name: name.into(), connected, mode: connected.then(|| "1920x1080".to_string()) }
}

/// The Display screen, opened from Settings row 7 (the read is asked for at once).
fn on_display(outputs: Vec<Output>) -> Core {
    let mut c = Core::new("en", 100);
    c.apply(Action::TabNext);
    for _ in 0..=7 {
        c.apply(Action::Down);
    }
    assert_eq!(c.apply(Action::Accept), vec![Request::DisplayRefresh]);
    c.apply_event(Event::Display(DisplaySnapshot { outputs }));
    c
}

#[test]
fn mirror_and_extend_need_two_connected_outputs() {
    let single = on_display(vec![output("eDP-1", true), output("HDMI-1", false)]);
    assert_eq!(single.display().rows(), vec![Row::Only(0), Row::Detect]);
    let dual = on_display(vec![output("eDP-1", true), output("HDMI-1", true), output("DP-1", false)]);
    assert_eq!(dual.display().rows(), vec![Row::Mirror, Row::Extend, Row::Only(0), Row::Only(1), Row::Detect]);
}

#[test]
fn accept_mirror_saves_the_mode_and_applies_it() {
    let mut c = on_display(vec![output("eDP-1", true), output("HDMI-1", true)]);
    let reqs = c.apply(Action::Accept);
    assert!(matches!(&reqs[0], Request::SavePrefs { display_mode, display_output, .. } if display_mode == "mirror" && display_output.is_empty()));
    assert_eq!(reqs.last(), Some(&Request::DisplayApply(DisplayMode::Mirror)));
    assert!(c.display().is_current(&Row::Mirror));
}

#[test]
fn only_an_output_and_detect_again() {
    let mut c = on_display(vec![output("eDP-1", true), output("HDMI-1", true)]);
    // Rows: Mirror, Extend, Only(eDP-1), Only(HDMI-1), Detect.
    for _ in 0..3 {
        c.apply(Action::Down);
    }
    let reqs = c.apply(Action::Accept);
    assert_eq!(reqs.last(), Some(&Request::DisplayApply(DisplayMode::Only("HDMI-1".into()))));
    assert!(matches!(&reqs[0], Request::SavePrefs { display_mode, display_output, .. } if display_mode == "only" && display_output == "HDMI-1"));
    c.apply(Action::Down);
    let reqs = c.apply(Action::Accept);
    assert_eq!(reqs.last(), Some(&Request::DisplayApply(DisplayMode::Auto)));
}

#[test]
fn a_failed_apply_is_shown_until_the_next_success() {
    let mut c = on_display(vec![output("eDP-1", true)]);
    c.apply_event(Event::DisplayResult { ok: false });
    assert!(c.display().failed());
    c.apply_event(Event::DisplayResult { ok: true });
    assert!(!c.display().failed());
}

#[test]
fn mode_preference_round_trips() {
    for (mode, output) in [("auto", ""), ("mirror", ""), ("extend", ""), ("only", "HDMI-1")] {
        let parsed = DisplayMode::from_pref(mode, output);
        assert_eq!(parsed.to_pref(), (mode.to_string(), output.to_string()));
    }
    assert_eq!(DisplayMode::from_pref("only", ""), DisplayMode::Auto, "only needs an output");
    assert_eq!(DisplayMode::from_pref("weird", "x"), DisplayMode::Auto);
}
