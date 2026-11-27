//! Settings > Save settings as a state machine (item 18): the explanation, the password the file needs (created twice, or
//! the current one, checked first), a mismatch and an empty password, a save over the file, and the storage that is not
//! there (PXE: the row is disabled). The helpers are in `flow_tests.rs`.

use super::flow_tests::{core_en, on_settings, opened_with, type_and_confirm};
use crate::core::{Action, Event, Gate, Phase, Request, Secret, SaveError, VaultError, VaultState, VaultWhy};

#[test]
fn without_storage_there_is_no_password_screen_and_save_settings_is_disabled() {
    let mut c = core_en();
    c.apply_event(Event::Vault(VaultState::Unavailable(VaultWhy::NoBootDevice)));
    assert_eq!(c.vault().boot().gate(), Gate::Done, "PXE: the app works without the vault");
    assert!(c.keyboard().is_none());
    on_settings(&mut c);
    for _ in 0..9 {
        c.apply(Action::Down);
    }
    assert!(c.apply(Action::Accept).is_empty());
    assert_eq!(c.vault().save().phase(), Phase::Closed, "the row is disabled: nothing opens");
}

#[test]
fn a_first_password_that_differs_from_its_repeat_is_refused_and_typed_again() {
    let mut c = core_en();
    c.apply_event(Event::Vault(VaultState::None));
    on_settings(&mut c);
    for _ in 0..9 {
        c.apply(Action::Down);
    }
    c.apply(Action::Accept);
    assert_eq!(c.vault().save().phase(), Phase::Explain);
    c.apply(Action::Accept);
    assert_eq!(c.keyboard().map(|k| k.purpose()), Some(crate::core::Purpose::VaultNew));
    assert!(type_and_confirm(&mut c, "abc").is_empty());
    assert!(type_and_confirm(&mut c, "abd").is_empty(), "the repeat differs: nothing is written");
    assert_eq!(c.vault().save().error(), Some(SaveError::Mismatch));
    assert_eq!(c.keyboard().map(|k| k.purpose()), Some(crate::core::Purpose::VaultNew));
}

#[test]
fn an_empty_first_password_is_refused() {
    let mut c = core_en();
    c.apply_event(Event::Vault(VaultState::None));
    on_settings(&mut c);
    for _ in 0..9 {
        c.apply(Action::Down);
    }
    c.apply(Action::Accept);
    c.apply(Action::Accept);
    assert!(type_and_confirm(&mut c, "").is_empty());
    assert_eq!(c.vault().save().error(), Some(SaveError::Empty));
    assert!(c.keyboard().is_some(), "the keyboard stays, marked");
}

#[test]
fn a_new_password_typed_twice_creates_the_file_and_closes_the_screen() {
    let mut c = core_en();
    c.apply_event(Event::Vault(VaultState::None));
    on_settings(&mut c);
    for _ in 0..9 {
        c.apply(Action::Down);
    }
    c.apply(Action::Accept);
    c.apply(Action::Accept);
    type_and_confirm(&mut c, "same");
    let requests = type_and_confirm(&mut c, "same");
    assert_eq!(requests, vec![Request::VaultSave { password: Secret::new("same"), create: true }]);
    assert_eq!(c.vault().save().phase(), Phase::Busy);
    c.apply_event(Event::SettingsSaved);
    assert_eq!(c.vault().save().phase(), Phase::Closed);
    assert_eq!(c.vault().state(), VaultState::Open);
    assert!(c.vault().has_password());
}

#[test]
fn a_save_over_a_file_asks_the_current_password_and_checks_it_first() {
    // Continued without: a fresh session with the file locked and no password in memory.
    let mut locked = core_en();
    locked.apply_event(Event::Vault(VaultState::Locked));
    locked.close_keyboard();
    locked.apply(Action::Down);
    locked.apply(Action::Down);
    locked.apply(Action::Accept);
    on_settings(&mut locked);
    for _ in 0..9 {
        locked.apply(Action::Down);
    }
    locked.apply(Action::Accept);
    locked.apply(Action::Accept);
    assert_eq!(locked.keyboard().map(|k| k.purpose()), Some(crate::core::Purpose::VaultCurrent));
    let check = type_and_confirm(&mut locked, "wrong");
    assert_eq!(check, vec![Request::VaultCheck { password: Secret::new("wrong") }], "checked before any write");
    locked.apply_event(Event::VaultChecked(Err(VaultError::WrongPassword)));
    assert_eq!(locked.vault().save().error(), Some(SaveError::WrongPassword));
    assert_eq!(locked.vault().save().phase(), Phase::Explain);
    locked.apply(Action::Accept);
    let check = type_and_confirm(&mut locked, "pw");
    assert_eq!(check, vec![Request::VaultCheck { password: Secret::new("pw") }]);
    let save = locked.apply_event(Event::VaultChecked(Ok(())));
    assert_eq!(save, vec![Request::VaultSave { password: Secret::new("pw"), create: false }]);
}

#[test]
fn a_stick_whose_first_read_failed_is_read_again_before_a_save_writes_anything() {
    let mut c = core_en();
    c.apply_event(Event::VaultFailed(VaultError::Mount));
    on_settings(&mut c);
    for _ in 0..9 {
        c.apply(Action::Down);
    }
    c.apply(Action::Accept);
    assert_eq!(c.apply(Action::Accept), vec![Request::VaultRefresh], "Continue reads the stick first");
    assert!(c.keyboard().is_none(), "no new password is asked while the state is unknown");
    assert!(c.apply(Action::Accept).is_empty(), "a second Continue waits for the read");
    // The file is there after all: the save asks for its current password, it does not create one.
    assert!(c.apply_event(Event::Vault(VaultState::Locked)).is_empty());
    assert_eq!(c.keyboard().map(|k| k.purpose()), Some(crate::core::Purpose::VaultCurrent));
}

#[test]
fn a_failed_read_before_a_save_says_why_and_writes_nothing() {
    let mut c = core_en();
    c.apply_event(Event::VaultFailed(VaultError::Mount));
    on_settings(&mut c);
    for _ in 0..9 {
        c.apply(Action::Down);
    }
    c.apply(Action::Accept);
    assert_eq!(c.apply(Action::Accept), vec![Request::VaultRefresh]);
    assert!(c.apply_event(Event::VaultFailed(VaultError::Mount)).is_empty());
    assert_eq!(c.vault().save().phase(), Phase::Explain);
    assert_eq!(c.vault().save().error(), Some(SaveError::Failed));
    assert!(c.keyboard().is_none());
}

#[test]
fn a_save_with_the_password_in_memory_writes_at_once_after_the_explanation() {
    let mut c = core_en();
    opened_with(&mut c, "pw");
    on_settings(&mut c);
    for _ in 0..9 {
        c.apply(Action::Down);
    }
    c.apply(Action::Accept);
    assert_eq!(c.vault().save().phase(), Phase::Explain, "the explanation first, with the place");
    assert_eq!(c.apply(Action::Accept), vec![Request::VaultSave { password: Secret::new("pw"), create: false }]);
}

#[test]
fn cancel_on_the_explanation_writes_nothing() {
    let mut c = core_en();
    opened_with(&mut c, "pw");
    on_settings(&mut c);
    for _ in 0..9 {
        c.apply(Action::Down);
    }
    c.apply(Action::Accept);
    c.apply(Action::Down);
    assert!(c.apply(Action::Accept).is_empty());
    assert_eq!(c.vault().save().phase(), Phase::Closed);
}

