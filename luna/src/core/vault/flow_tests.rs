//! The first screen and Save settings as state machines (item 18): open ok, wrong, continue without, delete with confirm
//! and cancel, the language picker only when no language is saved, the first password mismatched and empty, PXE, the
//! autosave debounce and its one-at-a-time, and Power off's save. Keyboard confirms use `Action::Menu` (the key that
//! takes the text as typed).

use super::super::types::{Action, Event, Prefs, Request, Secret, VaultError, VaultState};
use super::super::{ConfirmKind, Core, Gate, ToastKind};
use std::time::Duration;

/// A core as the loop starts it: the first screen waits for the stick's answer.
fn fresh(lang: &str) -> Core {
    let mut c = Core::new(lang, 100);
    c.vault_start();
    c
}

/// Same, with the language set (the first screen goes straight to Home after the vault answer).
pub(super) fn core_en() -> Core {
    fresh("en")
}

/// Types `text` on the open keyboard and confirms it.
pub(super) fn type_and_confirm(c: &mut Core, text: &str) -> Vec<Request> {
    c.type_text(text);
    c.apply(Action::Menu)
}

/// The first answer of the owner is a locked file: the password screen, keyboard open.
fn locked_boot(c: &mut Core) {
    c.apply_event(Event::Vault(VaultState::Locked));
}

pub(super) fn opened_with(c: &mut Core, password: &str) {
    locked_boot(c);
    assert_eq!(type_and_confirm(c, password), vec![Request::VaultOpen { password: Secret::new(password) }]);
    c.apply_event(Event::VaultOpened(Ok(())));
}

/// Settings tab with the focus on item 0 (the first Down leaves the tab bar).
pub(super) fn on_settings(c: &mut Core) {
    c.apply(Action::TabNext);
    c.apply(Action::Down);
}

#[test]
fn a_locked_file_opens_the_password_screen_with_the_keyboard_first() {
    let mut c = core_en();
    assert_eq!(c.vault().boot().gate(), Gate::Waiting, "blank until the owner answers");
    assert_eq!(c.vault_start(), vec![Request::VaultRefresh], "a new start asks the stick again");
    locked_boot(&mut c);
    assert_eq!(c.vault().boot().gate(), Gate::Password);
    let kb = c.keyboard().expect("the keyboard opens at once");
    assert_eq!(kb.purpose(), crate::core::Purpose::VaultOpen);
    assert_eq!(kb.mode(), crate::core::Mode::Password);
}

#[test]
fn the_right_password_opens_the_vault_and_asks_for_the_reloads_and_the_prefs() {
    let mut c = core_en();
    locked_boot(&mut c);
    assert_eq!(type_and_confirm(&mut c, "pw"), vec![Request::VaultOpen { password: Secret::new("pw") }]);
    assert!(c.vault().boot().busy());
    let requests = c.apply_event(Event::VaultOpened(Ok(())));
    assert_eq!(
        requests,
        vec![Request::NetReloadConnections, Request::BtRestart, Request::RefreshHosts, Request::PrefsRefresh]
    );
    assert_eq!(c.vault().boot().gate(), Gate::Done);
    assert_eq!(c.vault().state(), VaultState::Open);
    assert!(c.vault().has_password(), "this session keeps the password for the autosave");
    assert!(c.keyboard().is_none());
}

#[test]
fn the_prefs_read_after_a_restore_are_applied() {
    let mut c = core_en();
    opened_with(&mut c, "pw");
    c.apply_event(Event::Prefs(Prefs {
        lang: "pt_BR".into(),
        text_scale: 125,
        auto_pad: false,
        audio_sink: String::new(),
        display_mode: "auto".into(),
        display_output: String::new(),
        bitrate: 0,
    }));
    assert_eq!((c.lang(), c.text_scale(), c.auto_pad()), ("pt_BR", 125, false));
}

#[test]
fn a_wrong_password_only_shows_the_error_and_nothing_is_kept() {
    let mut c = core_en();
    locked_boot(&mut c);
    type_and_confirm(&mut c, "wrong");
    let requests = c.apply_event(Event::VaultOpened(Err(VaultError::WrongPassword)));
    assert!(requests.is_empty(), "no lockout: nothing else is asked");
    assert_eq!(c.vault().boot().gate(), Gate::Password);
    assert_eq!(c.vault().boot().error(), Some(VaultError::WrongPassword));
    assert!(!c.vault().has_password());
    assert!(!c.vault().boot().busy());
    // Accept on the password row opens the keyboard again, and the next try can work.
    c.apply(Action::Accept);
    assert!(c.keyboard().is_some());
}

#[test]
fn an_empty_password_is_refused_and_the_keyboard_stays_open() {
    let mut c = core_en();
    locked_boot(&mut c);
    assert!(type_and_confirm(&mut c, "").is_empty());
    assert!(c.keyboard().is_some());
}

#[test]
fn continue_without_saved_settings_leaves_the_file_alone() {
    let mut c = core_en();
    locked_boot(&mut c);
    c.close_keyboard();
    c.apply(Action::Down);
    c.apply(Action::Down);
    assert_eq!(c.vault().boot().focus(), 2);
    assert!(c.apply(Action::Accept).is_empty(), "no owner request: the file is not touched");
    assert_eq!(c.vault().boot().gate(), Gate::Done);
    assert_eq!(c.vault().state(), VaultState::Locked, "the file is still there for the next boot");
    assert!(!c.vault().has_password());
}

#[test]
fn delete_asks_first_and_cancel_keeps_the_file() {
    let mut c = core_en();
    locked_boot(&mut c);
    c.close_keyboard();
    for _ in 0..3 {
        c.apply(Action::Down);
    }
    assert!(c.apply(Action::Accept).is_empty());
    assert_eq!(c.confirm(), Some(ConfirmKind::DeleteVault));
    assert!(c.apply(Action::Accept).is_empty(), "the default focus is Cancel");
    assert_eq!(c.confirm(), None);
    assert_eq!(c.vault().boot().gate(), Gate::Password);
}

#[test]
fn delete_with_confirm_needs_no_password_and_the_first_screen_goes_on() {
    let mut c = core_en();
    locked_boot(&mut c);
    c.close_keyboard();
    for _ in 0..3 {
        c.apply(Action::Down);
    }
    c.apply(Action::Accept);
    c.apply(Action::Right);
    assert_eq!(c.apply(Action::Accept), vec![Request::VaultDelete]);
    c.apply_event(Event::Vault(VaultState::None));
    assert_eq!(c.vault().state(), VaultState::None);
    assert_eq!(c.vault().boot().gate(), Gate::Done);
}

#[test]
fn a_failed_delete_says_why_on_the_password_screen() {
    let mut c = core_en();
    locked_boot(&mut c);
    c.close_keyboard();
    for _ in 0..3 {
        c.apply(Action::Down);
    }
    c.apply(Action::Accept);
    c.apply(Action::Right);
    c.apply(Action::Accept);
    c.apply_event(Event::VaultFailed(VaultError::Io));
    assert_eq!(c.vault().boot().error(), Some(VaultError::Io));
    assert_eq!(c.vault().boot().gate(), Gate::Password);
    assert!(!c.vault().boot().busy());
}

#[test]
fn the_language_picker_comes_only_when_no_language_is_saved() {
    let mut c = fresh("");
    c.apply_event(Event::Vault(VaultState::None));
    assert_eq!(c.vault().boot().gate(), Gate::Language);
    c.apply(Action::Down);
    let saved = c.apply(Action::Accept);
    assert!(
        matches!(saved.as_slice(), [Request::SavePrefs { lang, .. }, Request::SetLanguage(chosen)]
            if lang == "pt_BR" && chosen == "pt_BR")
    );
    assert_eq!((c.lang(), c.vault().boot().gate()), ("pt_BR", Gate::Done));

    let mut with_lang = core_en();
    with_lang.apply_event(Event::Vault(VaultState::None));
    assert_eq!(with_lang.vault().boot().gate(), Gate::Done, "a saved language skips the picker");
}

#[test]
fn the_picker_walks_the_eight_languages_and_wraps() {
    for (i, lang) in crate::core::LANGS.iter().enumerate() {
        let mut c = fresh("");
        c.apply_event(Event::Vault(VaultState::None));
        for _ in 0..i {
            c.apply(Action::Down);
        }
        assert_eq!(c.vault().boot().focus(), i);
        let requests = c.apply(Action::Accept);
        assert!(requests.iter().any(|r| matches!(r, Request::SetLanguage(l) if l == lang)));
        assert_eq!((c.lang(), c.vault().boot().gate()), (*lang, Gate::Done));
    }
    let mut c = fresh("");
    c.apply_event(Event::Vault(VaultState::None));
    for _ in 0..8 {
        c.apply(Action::Down);
    }
    assert_eq!(c.vault().boot().focus(), 0, "after the last comes the first");
    c.apply(Action::Up);
    assert_eq!(c.vault().boot().focus(), 7, "and back the other way");
}

#[test]
fn continuing_without_the_file_goes_to_the_picker_when_no_language_is_saved() {
    let mut c = fresh("");
    locked_boot(&mut c);
    c.close_keyboard();
    c.apply(Action::Down);
    c.apply(Action::Down);
    c.apply(Action::Accept);
    assert_eq!(c.vault().boot().gate(), Gate::Language);
}

#[test]
fn a_change_to_the_settings_autosaves_after_the_debounce() {
    let mut c = core_en();
    opened_with(&mut c, "pw");
    c.set_clock(Duration::from_secs(10));
    c.apply_event(Event::ConfigDirty);
    c.set_clock(Duration::from_millis(12_900));
    assert!(c.vault_tick().is_empty(), "inside the debounce: nothing yet");
    c.set_clock(Duration::from_secs(12));
    c.apply_event(Event::ConfigDirty);
    c.set_clock(Duration::from_secs(14));
    assert!(c.vault_tick().is_empty(), "the second change moved the save three seconds on");
    c.set_clock(Duration::from_secs(15));
    assert_eq!(c.vault_tick(), vec![Request::VaultSave { password: Secret::new("pw"), create: false }]);
}

#[test]
fn only_one_save_is_in_flight_and_a_change_during_it_waits_for_the_answer() {
    let mut c = core_en();
    opened_with(&mut c, "pw");
    c.set_clock(Duration::from_secs(10));
    c.apply_event(Event::ConfigDirty);
    c.set_clock(Duration::from_secs(14));
    assert_eq!(c.vault_tick(), vec![Request::VaultSave { password: Secret::new("pw"), create: false }]);
    // A change while that save runs: the debounce passes, but nothing new is sent until the answer.
    c.apply_event(Event::ConfigDirty);
    c.set_clock(Duration::from_secs(30));
    assert!(c.vault_tick().is_empty(), "one at a time");
    c.apply_event(Event::SettingsSaved);
    assert_eq!(c.vault_tick(), vec![Request::VaultSave { password: Secret::new("pw"), create: false }]);
}

#[test]
fn a_change_without_a_password_in_memory_does_not_autosave() {
    let mut c = core_en();
    c.apply_event(Event::Vault(VaultState::Locked));
    c.set_clock(Duration::from_secs(10));
    c.apply_event(Event::ConfigDirty);
    c.set_clock(Duration::from_secs(60));
    assert!(c.vault_tick().is_empty());
}

#[test]
fn a_preference_change_is_a_change_too() {
    let mut c = core_en();
    opened_with(&mut c, "pw");
    c.set_clock(Duration::from_secs(10));
    on_settings(&mut c);
    // Settings row 1: text size, to the right.
    c.apply(Action::Down);
    let saved = c.apply(Action::Right);
    assert!(matches!(saved.as_slice(), [Request::SavePrefs { .. }]));
    c.set_clock(Duration::from_secs(14));
    assert_eq!(c.vault_tick(), vec![Request::VaultSave { password: Secret::new("pw"), create: false }]);
}

#[test]
fn power_off_with_the_password_in_memory_saves_first_and_then_goes_off() {
    let mut c = core_en();
    opened_with(&mut c, "pw");
    c.apply(Action::TabNext);
    c.apply(Action::TabNext);
    c.apply(Action::Down);
    c.apply(Action::Accept);
    c.apply(Action::Right);
    assert_eq!(c.apply(Action::Accept), vec![Request::VaultSave { password: Secret::new("pw"), create: false }]);
    assert_eq!(c.apply_event(Event::SettingsSaved), vec![Request::PowerOff]);
    assert!(!c.vault().power_failed());
}

#[test]
fn a_failed_save_before_power_off_keeps_the_computer_on_and_says_so() {
    let mut c = core_en();
    opened_with(&mut c, "pw");
    c.apply(Action::TabNext);
    c.apply(Action::TabNext);
    c.apply(Action::Down);
    c.apply(Action::Accept);
    c.apply(Action::Right);
    c.apply(Action::Accept);
    assert!(c.apply_event(Event::VaultFailed(VaultError::Mount)).is_empty());
    assert!(c.vault().power_failed());
    assert_eq!(c.vault().last_error(), Some(VaultError::Mount));
}

#[test]
fn after_a_failed_save_the_power_off_popup_offers_power_off_without_saving() {
    let mut c = core_en();
    opened_with(&mut c, "pw");
    c.apply(Action::TabNext);
    c.apply(Action::TabNext);
    c.apply(Action::Down);
    c.apply(Action::Accept);
    c.apply(Action::Right);
    assert_eq!(c.apply(Action::Accept), vec![Request::VaultSave { password: Secret::new("pw"), create: false }]);
    c.apply_event(Event::VaultFailed(VaultError::Mount));
    // The popup again: it says the save failed, and a yes is the power off with no save.
    c.apply(Action::Down);
    c.apply(Action::Accept);
    assert_eq!(c.confirm(), Some(ConfirmKind::PowerOff));
    assert!(c.vault().power_failed(), "the popup reads the failure");
    c.apply(Action::Right);
    assert_eq!(c.apply(Action::Accept), vec![Request::PowerOff]);
    assert!(!c.vault().power_failed());
}

#[test]
fn a_refused_power_off_is_a_toast() {
    let mut c = core_en();
    assert!(c.apply_event(Event::PowerFailed).is_empty());
    assert_eq!(c.toasts().iter().map(|t| t.kind).collect::<Vec<_>>(), vec![ToastKind::PowerOffFailed]);
}

#[test]
fn a_first_read_that_fails_lets_the_boot_go_on_with_the_same_toast() {
    let mut c = core_en();
    assert!(c.apply_event(Event::VaultFailed(VaultError::Mount)).is_empty());
    assert_eq!(c.vault().boot().gate(), Gate::Done);
    assert_eq!(c.toasts().iter().map(|t| t.kind).collect::<Vec<_>>(), vec![ToastKind::VaultSkipped]);
}

#[test]
fn a_stick_that_never_answers_lets_the_boot_go_on_after_thirty_seconds_with_a_toast() {
    let mut c = core_en();
    c.set_clock(Duration::from_secs(29));
    assert!(c.vault_tick().is_empty());
    assert_eq!(c.vault().boot().gate(), Gate::Waiting);
    c.set_clock(Duration::from_secs(30));
    assert!(c.vault_tick().is_empty(), "no request: the boot goes on without the saved settings");
    assert_eq!(c.vault().boot().gate(), Gate::Done);
    assert_eq!(c.toasts().iter().map(|t| t.kind).collect::<Vec<_>>(), vec![ToastKind::VaultSkipped]);
    c.apply_event(Event::Vault(VaultState::Locked));
    assert_eq!(c.vault().boot().gate(), Gate::Done, "a late answer does not bring the screen back");
}

#[test]
fn a_save_asked_during_another_one_waits_and_then_goes() {
    let mut c = core_en();
    opened_with(&mut c, "pw");
    c.set_clock(Duration::from_secs(1));
    c.apply_event(Event::ConfigDirty);
    c.set_clock(Duration::from_secs(5));
    assert_eq!(c.vault_tick().len(), 1);
    // Power off asks for a save while the autosave runs: it is queued, and the power off waits for the queued one.
    c.apply(Action::TabNext);
    c.apply(Action::TabNext);
    c.apply(Action::Down);
    c.apply(Action::Accept);
    c.apply(Action::Right);
    assert!(c.apply(Action::Accept).is_empty());
    assert_eq!(c.apply_event(Event::SettingsSaved), vec![Request::VaultSave { password: Secret::new("pw"), create: false }]);
    assert_eq!(c.apply_event(Event::SettingsSaved), vec![Request::PowerOff]);
}

#[test]
fn a_failed_save_is_read_by_the_screen_that_asked() {
    let mut c = core_en();
    opened_with(&mut c, "pw");
    c.set_clock(Duration::from_secs(1));
    c.apply_event(Event::ConfigDirty);
    c.set_clock(Duration::from_secs(5));
    c.vault_tick();
    c.apply_event(Event::VaultFailed(VaultError::Io));
    assert_eq!(c.vault().last_error(), Some(VaultError::Io));
    assert!(!c.vault().power_failed());
}
