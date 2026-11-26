use super::{serve, Screens};
use crate::core::{DisplayMode, DisplayOutput as Output, DisplaySnapshot, Event, Request};
use std::sync::mpsc;

/// Fake screens: the outputs it reports, and the modes it was asked for (`fail` makes a change fail).
struct Fake {
    outputs: Vec<Output>,
    applied: Vec<DisplayMode>,
    fail: bool,
}

impl Screens for Fake {
    fn outputs(&mut self) -> Result<DisplaySnapshot, String> {
        Ok(DisplaySnapshot { outputs: self.outputs.clone() })
    }

    fn apply(&mut self, mode: &DisplayMode) -> Result<(), String> {
        self.applied.push(mode.clone());
        if self.fail {
            Err("moon-display failed".into())
        } else {
            Ok(())
        }
    }
}

fn screen(name: &str) -> Output {
    Output { name: name.into(), connected: true, mode: Some("1920x1080".into()) }
}

fn run(fake: &mut Fake, initial: DisplayMode, requests: Vec<Request>) -> Vec<Event> {
    let (req_tx, req_rx) = mpsc::channel();
    let (ev_tx, ev_rx) = mpsc::channel();
    for r in requests {
        req_tx.send(r).unwrap();
    }
    drop(req_tx);
    serve(fake, initial, &req_rx, &ev_tx);
    drop(ev_tx);
    ev_rx.try_iter().collect()
}

#[test]
fn the_preference_is_applied_at_start_unless_it_is_auto() {
    let mut fake = Fake { outputs: vec![screen("eDP-1")], applied: vec![], fail: false };
    run(&mut fake, DisplayMode::Mirror, vec![]);
    assert_eq!(fake.applied, vec![DisplayMode::Mirror]);
    let mut fake = Fake { outputs: vec![screen("eDP-1")], applied: vec![], fail: false };
    let events = run(&mut fake, DisplayMode::Auto, vec![]);
    assert!(fake.applied.is_empty());
    assert_eq!(events, vec![Event::Display(DisplaySnapshot { outputs: vec![screen("eDP-1")] })]);
}

#[test]
fn a_change_that_works_is_saved_and_read_back() {
    let mut fake = Fake { outputs: vec![screen("eDP-1"), screen("HDMI-1")], applied: vec![], fail: false };
    let events = run(&mut fake, DisplayMode::Auto, vec![Request::DisplayApply(DisplayMode::Extend)]);
    assert_eq!(fake.applied, vec![DisplayMode::Extend]);
    assert!(events.contains(&Event::DisplayResult { ok: true }));
    assert!(events.contains(&Event::ConfigDirty));
    assert!(matches!(events.last(), Some(Event::Display(_))));
}

#[test]
fn a_change_that_fails_is_reported_and_saves_nothing() {
    let mut fake = Fake { outputs: vec![screen("eDP-1")], applied: vec![], fail: true };
    let events = run(&mut fake, DisplayMode::Auto, vec![Request::DisplayApply(DisplayMode::Only("HDMI-1".into()))]);
    assert!(events.contains(&Event::DisplayResult { ok: false }));
    assert!(!events.contains(&Event::ConfigDirty));
}

#[test]
fn refresh_reads_the_outputs() {
    let mut fake = Fake { outputs: vec![screen("eDP-1")], applied: vec![], fail: false };
    let events = run(&mut fake, DisplayMode::Auto, vec![Request::DisplayRefresh]);
    assert_eq!(events.len(), 2, "the first read and the refresh");
}
