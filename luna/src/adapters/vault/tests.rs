//! The vault's unit tests: the format (round trip, header, wrong password), and the owner's loop over a fake `Vault`.
//! The archive is in `vault/archive/tests.rs`, the locator in `vault/locate/tests.rs`, the real pendrive and the
//! `openssl` interop in `tests/vault_openssl.rs`.

use super::format::{self, MAGIC};
use super::archive;
use super::owner::{refuse_overwrite, serve, verify, DIR, FILE};
use super::Vault;
use crate::core::{Event, Request, Secret, VaultError, VaultState, VaultWhy};
use std::sync::mpsc;

#[test]
fn the_file_starts_with_the_openssl_header_and_round_trips() {
    let pw = Secret::new("correct horse");
    let sealed = format::encrypt_with_salt(b"hello vault", &pw, &[7; 8]);
    assert_eq!(&sealed[..8], MAGIC);
    assert_eq!(&sealed[8..16], &[7; 8]);
    assert_eq!(sealed.len() % 16, 0);
    assert_eq!(&*format::decrypt(&sealed, &pw).unwrap(), b"hello vault");
}

#[test]
fn a_wrong_password_is_a_clean_error() {
    let sealed = format::encrypt_with_salt(b"hello vault", &Secret::new("right"), &[1; 8]);
    assert_eq!(format::decrypt(&sealed, &Secret::new("wrong")).map(|_| ()), Err(VaultError::WrongPassword));
}

#[test]
fn a_file_without_the_header_or_with_a_partial_block_is_refused() {
    let pw = Secret::new("x");
    assert_eq!(format::decrypt(b"plain text file, not encrypted at all", &pw).map(|_| ()), Err(VaultError::WrongPassword));
    let mut sealed = format::encrypt_with_salt(b"abc", &pw, &[2; 8]);
    sealed.truncate(sealed.len() - 5);
    assert_eq!(format::decrypt(&sealed, &pw).map(|_| ()), Err(VaultError::WrongPassword));
}

/// A fake vault that answers with what it was given and counts the calls.
#[derive(Default)]
struct Fake {
    exists: Option<Result<bool, VaultError>>,
    open: Option<Result<(), VaultError>>,
    save: Option<Result<(), VaultError>>,
    delete: Option<Result<(), VaultError>>,
    check: Option<Result<(), VaultError>>,
    place: Option<String>,
    calls: Vec<&'static str>,
}

impl Vault for Fake {
    fn exists(&mut self) -> Result<bool, VaultError> {
        self.calls.push("exists");
        self.exists.unwrap_or(Ok(false))
    }
    fn open(&mut self, _password: &Secret) -> Result<(), VaultError> {
        self.calls.push("open");
        self.open.unwrap_or(Ok(()))
    }
    fn save(&mut self, _password: &Secret, _create: bool) -> Result<(), VaultError> {
        self.calls.push("save");
        self.save.unwrap_or(Ok(()))
    }
    fn delete(&mut self) -> Result<(), VaultError> {
        self.calls.push("delete");
        self.delete.unwrap_or(Ok(()))
    }
    fn check(&mut self, _password: &Secret) -> Result<(), VaultError> {
        self.calls.push("check");
        self.check.unwrap_or(Ok(()))
    }
    fn place(&self) -> Option<String> {
        self.place.clone()
    }
}

/// Sends the requests to the loop in order, closes them, and collects every event.
fn run(mut fake: Fake, requests: Vec<Request>) -> (Vec<Event>, Vec<&'static str>) {
    let (tx, rx) = mpsc::channel();
    let (ev_tx, ev_rx) = mpsc::channel();
    for r in requests {
        tx.send(r).unwrap();
    }
    drop(tx);
    serve(&mut fake, &rx, &ev_tx);
    drop(ev_tx);
    (ev_rx.iter().collect(), fake.calls)
}

#[test]
fn refresh_reports_none_locked_or_unavailable() {
    let none = Fake { exists: Some(Ok(false)), ..Fake::default() };
    assert_eq!(run(none, vec![Request::VaultRefresh]).0, vec![Event::Vault(VaultState::None)]);
    let locked = Fake { exists: Some(Ok(true)), ..Fake::default() };
    assert_eq!(run(locked, vec![Request::VaultRefresh]).0, vec![Event::Vault(VaultState::Locked)]);
    let pxe = Fake { exists: Some(Err(VaultError::Unavailable(VaultWhy::NoBootDevice))), ..Fake::default() };
    assert_eq!(
        run(pxe, vec![Request::VaultRefresh]).0,
        vec![Event::Vault(VaultState::Unavailable(VaultWhy::NoBootDevice))]
    );
    let io = Fake { exists: Some(Err(VaultError::Mount)), ..Fake::default() };
    assert_eq!(run(io, vec![Request::VaultRefresh]).0, vec![Event::VaultFailed(VaultError::Mount)]);
}

#[test]
fn open_answers_with_the_result_and_the_password_is_not_kept() {
    let ok = Fake::default();
    let (events, calls) = run(ok, vec![Request::VaultOpen { password: Secret::new("pw") }]);
    assert_eq!(events, vec![Event::VaultOpened(Ok(()))]);
    assert_eq!(calls, vec!["open"]);
    let wrong = Fake { open: Some(Err(VaultError::WrongPassword)), ..Fake::default() };
    assert_eq!(
        run(wrong, vec![Request::VaultOpen { password: Secret::new("no") }]).0,
        vec![Event::VaultOpened(Err(VaultError::WrongPassword))]
    );
}

#[test]
fn save_success_sends_settings_saved_and_failure_sends_the_reason() {
    let (events, _) = run(Fake::default(), vec![Request::VaultSave { password: Secret::new("pw"), create: false }]);
    assert_eq!(events, vec![Event::SettingsSaved]);
    let failed = Fake { save: Some(Err(VaultError::Mount)), ..Fake::default() };
    assert_eq!(
        run(failed, vec![Request::VaultSave { password: Secret::new("pw"), create: false }]).0,
        vec![Event::VaultFailed(VaultError::Mount)]
    );
}

#[test]
fn delete_needs_no_password_and_ends_as_none() {
    let (events, calls) = run(Fake::default(), vec![Request::VaultDelete]);
    assert_eq!(events, vec![Event::Vault(VaultState::None)]);
    assert_eq!(calls, vec!["delete"]);
}

#[test]
fn other_owners_requests_are_ignored_and_the_loop_goes_on() {
    let (events, calls) = run(Fake::default(), vec![Request::SystemRefresh, Request::VaultRefresh]);
    assert_eq!(events, vec![Event::Vault(VaultState::None)]);
    assert_eq!(calls, vec!["exists"]);
}

#[test]
fn check_decrypts_only_and_answers_with_the_result() {
    let fake = Fake { check: Some(Err(VaultError::WrongPassword)), ..Fake::default() };
    let pw = Secret::new("pw");
    let (events, calls) = run(fake, vec![Request::VaultCheck { password: pw }]);
    assert_eq!(events, vec![Event::VaultChecked(Err(VaultError::WrongPassword))]);
    assert_eq!(calls, vec!["check"], "no open and no save: nothing is restored or written");
}

#[test]
fn refresh_sends_the_place_after_the_state_when_storage_is_found() {
    let fake = Fake { place: Some("/dev/sdb1 (LUNADATA)".into()), ..Fake::default() };
    let (events, _) = run(fake, vec![Request::VaultRefresh]);
    assert_eq!(
        events,
        vec![Event::Vault(VaultState::None), Event::VaultPlace("/dev/sdb1 (LUNADATA)".into())]
    );
}

#[test]
fn refresh_without_storage_sends_only_the_state() {
    let (events, _) = run(Fake::default(), vec![Request::VaultRefresh]);
    assert_eq!(events, vec![Event::Vault(VaultState::None)]);
}

/// Random bytes, fixed seed: stands in for what a wrong password decrypts to.
fn garbage(len: usize) -> Vec<u8> {
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect()
}

#[test]
fn a_wrong_password_whose_padding_passes_is_refused_by_the_archive_check() {
    // Valid PKCS#7 padding happens for about one wrong password in 256: the padding alone cannot tell a right password
    // from a wrong one. The check goes on to the archive, so the save that would re-encrypt the file never runs.
    let sealed = format::encrypt_with_salt(&garbage(2048), &Secret::new("right"), &[9; 8]);
    assert!(format::decrypt(&sealed, &Secret::new("right")).is_ok(), "the padding passes");
    assert_eq!(verify(&sealed, &Secret::new("right")), Err(VaultError::WrongPassword));
}

#[test]
fn the_right_password_passes_the_check_of_a_real_archive() {
    let root = std::env::temp_dir().join(format!("luna-verify-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("root/.config/luna")).unwrap();
    std::fs::write(root.join("root/.config/luna/prefs.toml"), "lang = \"en\"\n").unwrap();
    let plain = archive::build(&root).unwrap();
    let sealed = format::encrypt_with_salt(&plain[..], &Secret::new("right"), &[3; 8]);
    assert_eq!(verify(&sealed, &Secret::new("right")), Ok(()));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_first_save_is_refused_when_a_file_is_already_there_and_a_failed_look_is_not_a_no() {
    let dir = std::env::temp_dir().join(format!("luna-create-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(DIR)).unwrap();
    let file = dir.join(DIR).join(FILE);
    assert_eq!(refuse_overwrite(&file, true), Ok(()), "no file yet");
    std::fs::write(&file, b"x").unwrap();
    assert_eq!(refuse_overwrite(&file, true), Err(VaultError::Exists));
    assert_eq!(refuse_overwrite(&file, false), Ok(()), "an open or a save of a read file may replace it");
    // A path under a regular file cannot be looked at: the answer is an error, not "no file" (which would allow a create).
    let under_file = file.join("deeper");
    assert_eq!(refuse_overwrite(&under_file, true), Err(VaultError::Io));
    let _ = std::fs::remove_dir_all(&dir);
}

