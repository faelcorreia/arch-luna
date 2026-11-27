use super::*;
use crate::core::{Decode, DisplayOutput, DisplaySnapshot, Support};

/// Settings with the focus on row 8 (System).
fn at_system_row() -> Core {
    let mut c = Core::new("en", 100);
    c.apply(Action::TabNext);
    for _ in 0..=SETTINGS_ROW {
        c.apply(Action::Down);
    }
    c
}

fn opened() -> Core {
    let mut c = at_system_row();
    c.apply(Action::Accept);
    c
}

#[test]
fn accept_on_row_8_opens_and_asks_for_a_read() {
    let mut c = at_system_row();
    assert_eq!(c.focus(), Focus::Item(SETTINGS_ROW));
    assert_eq!(c.apply(Action::Accept), vec![Request::SystemRefresh, Request::VaultRefresh]);
    assert!(c.system().is_open());
}

#[test]
fn back_closes_and_returns_to_the_row() {
    let mut c = opened();
    assert!(c.apply(Action::Back).is_empty());
    assert!(!c.system().is_open());
    assert_eq!(c.focus(), Focus::Item(SETTINGS_ROW));
}

#[test]
fn up_and_down_scroll_without_going_below_zero() {
    let mut c = opened();
    c.apply(Action::Up);
    assert_eq!(c.system().scroll(), 0);
    c.apply(Action::Down);
    c.apply(Action::Down);
    assert_eq!(c.system().scroll(), 2);
}

#[test]
fn diagnostics_run_one_at_a_time() {
    let mut c = opened();
    assert_eq!(c.apply(Action::Accept), vec![Request::GenerateDiagnostics]);
    assert_eq!(c.system().diag(), &DiagState::Running);
    assert!(c.apply(Action::Accept).is_empty());
}

#[test]
fn the_place_of_the_report_or_its_error_is_kept() {
    let mut c = opened();
    c.apply(Action::Accept);
    c.apply_event(Event::Diagnostics(Ok(ReportPlace::Local("/tmp/diag.txt".into()))));
    assert_eq!(c.system().diag(), &DiagState::Saved(ReportPlace::Local("/tmp/diag.txt".into())));
    c.apply(Action::Accept);
    c.apply_event(Event::Diagnostics(Err(DiagError::NotInstalled)));
    assert_eq!(c.system().diag(), &DiagState::Failed(DiagError::NotInstalled));
}

#[test]
fn facts_are_kept_and_the_resolution_comes_from_the_display_read() {
    let mut c = opened();
    assert_eq!(c.system_resolution(), None);
    let info = SystemInfo { version: "2026-11-26 1c2718a".into(), ram_total_mib: Some(15892), ..SystemInfo::default() };
    c.apply_event(Event::System(info.clone()));
    assert_eq!(c.system().info(), &info);
    let outputs = vec![DisplayOutput { name: "HDMI-1".into(), connected: true, mode: Some("1920x1080".into()) }];
    c.apply_event(Event::Display(DisplaySnapshot { outputs }));
    assert_eq!(c.system_resolution(), Some("1920x1080".into()));
}

#[test]
fn the_warning_needs_every_codec_known_not_to_decode() {
    let none = Decode { h264: Support::No, hevc: Support::No, av1: Support::No };
    assert!(none.nothing_decodes());
    let unknown = Decode::default();
    assert!(!unknown.nothing_decodes());
    let partial = Decode { h264: Support::Yes, ..none };
    assert!(!partial.nothing_decodes());
}
