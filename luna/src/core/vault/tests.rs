//! The vault's transitions in the core: which state each owner answer gives, when a failure is kept, and that a
//! successful open asks for the network and Bluetooth reloads.

use super::super::types::{Event, Request, Secret, VaultError, VaultState, VaultWhy};
use super::super::Core;

fn core() -> Core {
    Core::new("en", 100)
}

#[test]
fn a_fresh_core_has_no_vault_state_and_no_error() {
    let c = core();
    assert_eq!(c.vault().state(), VaultState::None);
    assert_eq!(c.vault().last_error(), None);
}

#[test]
fn a_refresh_sets_the_state_the_owner_reports() {
    let mut c = core();
    assert!(c.apply_event(Event::Vault(VaultState::Locked)).is_empty());
    assert_eq!(c.vault().state(), VaultState::Locked);
    c.apply_event(Event::Vault(VaultState::Unavailable(VaultWhy::NoBootDevice)));
    assert_eq!(c.vault().state(), VaultState::Unavailable(VaultWhy::NoBootDevice));
}

#[test]
fn a_refresh_after_an_open_keeps_open_until_a_delete() {
    let mut c = core();
    c.apply_event(Event::Vault(VaultState::Locked));
    c.apply_event(Event::VaultOpened(Ok(())));
    c.apply_event(Event::Vault(VaultState::Locked));
    assert_eq!(c.vault().state(), VaultState::Open);
    c.apply_event(Event::Vault(VaultState::None));
    assert_eq!(c.vault().state(), VaultState::None);
}

#[test]
fn a_successful_open_asks_for_the_network_and_bluetooth_reloads() {
    let mut c = core();
    c.apply_event(Event::Vault(VaultState::Locked));
    let requests = c.apply_event(Event::VaultOpened(Ok(())));
    assert_eq!(c.vault().state(), VaultState::Open);
    assert!(requests.contains(&Request::NetReloadConnections));
    assert!(requests.contains(&Request::BtRestart));
}

#[test]
fn a_wrong_password_keeps_the_state_and_shows_the_reason_without_reloads() {
    let mut c = core();
    c.apply_event(Event::Vault(VaultState::Locked));
    let requests = c.apply_event(Event::VaultOpened(Err(VaultError::WrongPassword)));
    assert!(requests.is_empty());
    assert_eq!(c.vault().state(), VaultState::Locked);
    assert_eq!(c.vault().last_error(), Some(VaultError::WrongPassword));
}

#[test]
fn a_save_opens_the_session_and_clears_the_last_error() {
    let mut c = core();
    c.apply_event(Event::VaultFailed(VaultError::Mount));
    assert_eq!(c.vault().last_error(), Some(VaultError::Mount));
    c.apply_event(Event::SettingsSaved);
    assert_eq!(c.vault().state(), VaultState::Open);
    assert_eq!(c.vault().last_error(), None);
}

#[test]
fn a_failed_save_or_delete_keeps_the_state() {
    let mut c = core();
    c.apply_event(Event::Vault(VaultState::Locked));
    c.apply_event(Event::VaultFailed(VaultError::Io));
    assert_eq!(c.vault().state(), VaultState::Locked);
    assert_eq!(c.vault().last_error(), Some(VaultError::Io));
}

#[test]
fn the_password_is_only_in_the_request_and_never_in_the_state() {
    let mut c = core();
    let request = Request::VaultSave { password: Secret::new("hunter2"), create: false };
    assert_eq!(format!("{request:?}").contains("hunter2"), false);
    c.apply_event(Event::SettingsSaved);
    assert!(!format!("{:?}", c.vault()).contains("hunter2"));
}
