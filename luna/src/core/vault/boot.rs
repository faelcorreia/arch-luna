//! The first screen (item 18). With a vault on the boot stick it is the password screen: the keyboard opens at once, and
//! the screen has the language (a session choice, saved as a preference), "Continue without saved settings" (the file
//! stays as it is, and the screen is back on the next boot) and "Delete saved settings" (asks first, no password).
//! With no vault, or after continuing without it, the language picker comes first when no language is saved. Until the
//! owner answers the first refresh the screen is blank. While it is on it takes the controls (`nav.rs` routes them
//! here). Pure: the vault's calls go through `vault.rs`. Tests in `core/vault/tests.rs`.

use super::PASSWORD_MAX;
use crate::core::{
    Action, ConfirmKind, Core, Mode, Opened, Purpose, Request, Secret, ToastKind, VaultError, VaultState, LANGS,
};
use std::time::Duration;

/// The first answer of the stick may take this long (the mount has its own 15 s limit). Past it the boot goes on without
/// the saved settings, and a toast says so.
pub const BOOT_WAIT: Duration = Duration::from_secs(30);

/// Where the boot is: waiting for the first answer (blank), the password screen, the language picker, or done. A new
/// core is `Done` (no first screen); the loop calls `vault_start`, which starts the wait for the stick.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Gate {
    Waiting,
    Password,
    Language,
    #[default]
    Done,
}

/// The password screen's items, top to bottom: the password (Accept opens the keyboard), the language, continue, delete.
pub const ITEM_PASSWORD: usize = 0;
pub const ITEM_LANGUAGE: usize = 1;
pub const ITEM_CONTINUE: usize = 2;
pub const ITEM_DELETE: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BootState {
    gate: Gate,
    focus: usize,
    /// The last open failed: the reason (a wrong password, or the owner could not read the file).
    error: Option<VaultError>,
    /// An open or a delete is on the owner's queue: the screen waits.
    busy: bool,
    /// The network check of the boot ran out while this screen was up: the Wi-Fi screen opens when it is done.
    wifi_wanted: bool,
    /// The core's clock when the wait for the stick began (`BOOT_WAIT` counts from here).
    wait_since: Option<Duration>,
}

impl BootState {
    pub fn gate(&self) -> Gate {
        self.gate
    }

    pub fn focus(&self) -> usize {
        self.focus
    }

    pub fn error(&self) -> Option<VaultError> {
        self.error
    }

    pub fn busy(&self) -> bool {
        self.busy
    }

    /// Starts the wait for the stick (`vault_start`): the first screen is blank until the first answer, or until
    /// `BOOT_WAIT` has passed on the core's clock.
    pub(in crate::core) fn start_wait(&mut self, clock: Duration) {
        self.gate = Gate::Waiting;
        self.wait_since = Some(clock);
    }
}

impl Core {
    /// Whether the first screen is up (it takes the controls, and nothing else is reachable).
    pub(in crate::core) fn boot_active(&self) -> bool {
        matches!(self.vault.boot.gate, Gate::Waiting | Gate::Password | Gate::Language)
    }

    /// The first answer, or a later one while the screen is up. A locked file opens the password screen; no file, no
    /// storage, or a screen that is past it goes to the language picker or on.
    pub(in crate::core) fn boot_vault_state(&mut self, state: VaultState) -> Vec<Request> {
        match self.vault.boot.gate {
            Gate::Waiting => match state {
                VaultState::Locked => {
                    self.vault.boot.gate = Gate::Password;
                    self.vault.boot.focus = ITEM_PASSWORD;
                    self.open_keyboard(Purpose::VaultOpen, Mode::Password, PASSWORD_MAX);
                    Vec::new()
                }
                _ => self.boot_resolve(),
            },
            Gate::Password => match state {
                VaultState::Locked | VaultState::Open => Vec::new(),
                _ => {
                    self.close_keyboard();
                    self.boot_resolve()
                }
            },
            _ => Vec::new(),
        }
    }

    /// The stick did not answer within `BOOT_WAIT`: the boot goes on without the saved settings (as "Continue without
    /// saved settings" does), and a toast says so. Once only, and only while the first screen waits.
    pub(in crate::core) fn boot_wait_expired(&mut self) -> Vec<Request> {
        let expired = self.vault.boot.gate == Gate::Waiting
            && self.vault.boot.wait_since.is_some_and(|since| self.clock >= since + BOOT_WAIT);
        if !expired {
            return Vec::new();
        }
        self.vault.boot.wait_since = None;
        self.toast_notice(ToastKind::VaultSkipped);
        self.boot_resolve()
    }

    /// The first refresh failed (the stick could not be mounted, or the vault thread did not start): the boot goes on
    /// without the saved settings, and a toast says so. A later refresh failure is only kept for the screen that asked.
    pub(in crate::core) fn boot_refresh_failed(&mut self) -> Vec<Request> {
        if self.vault.boot.gate == Gate::Waiting {
            self.vault.boot.wait_since = None;
            self.toast_notice(ToastKind::VaultSkipped);
            return self.boot_resolve();
        }
        Vec::new()
    }

    /// Language picker when no language is saved, otherwise done.
    fn boot_resolve(&mut self) -> Vec<Request> {
        self.vault.boot.busy = false;
        self.vault.boot.focus = ITEM_PASSWORD;
        if self.lang.is_empty() {
            self.vault.boot.gate = Gate::Language;
            self.vault.boot.focus = 0;
            Vec::new()
        } else {
            self.boot_done()
        }
    }

    /// The boot is over: the Wi-Fi screen opens if the boot network check ran out while this screen was up.
    fn boot_done(&mut self) -> Vec<Request> {
        self.vault.boot.gate = Gate::Done;
        self.vault.boot.busy = false;
        if std::mem::take(&mut self.vault.boot.wifi_wanted) && !self.net.online() {
            return self.open_wifi(Opened::Boot);
        }
        Vec::new()
    }

    /// The boot network check ran out: while the first screen is up, the Wi-Fi screen waits for it to be over.
    pub(in crate::core) fn boot_wifi_later(&mut self) {
        self.vault.boot.wifi_wanted = true;
    }

    /// The file opened: the restored settings are the session's, so no language picker follows.
    pub(in crate::core) fn boot_opened(&mut self) -> Vec<Request> {
        self.vault.boot.error = None;
        self.boot_done()
    }

    /// The open or the delete failed: the screen says why and waits for the next try.
    pub(in crate::core) fn boot_open_failed(&mut self, e: VaultError) -> Vec<Request> {
        self.vault.boot.busy = false;
        self.vault.boot.error = Some(e);
        Vec::new()
    }

    /// Routes the controls to the first screen.
    pub(in crate::core) fn apply_boot(&mut self, action: Action) -> Vec<Request> {
        match self.vault.boot.gate {
            Gate::Language => {
                let last = LANGS.len() - 1;
                match action {
                    Action::Up => self.vault.boot.focus = self.vault.boot.focus.checked_sub(1).unwrap_or(last),
                    Action::Down => self.vault.boot.focus = (self.vault.boot.focus + 1) % LANGS.len(),
                    Action::Accept => {
                        let lang = LANGS[self.vault.boot.focus.min(last)];
                        return self.boot_language(lang);
                    }
                    _ => {}
                }
            },
            Gate::Password if !self.vault.boot.busy => match action {
                Action::Up => self.vault.boot.focus = self.vault.boot.focus.saturating_sub(1),
                Action::Down => self.vault.boot.focus = (self.vault.boot.focus + 1).min(ITEM_DELETE),
                Action::Left if self.vault.boot.focus == ITEM_LANGUAGE => return self.boot_cycle_lang(-1),
                Action::Right if self.vault.boot.focus == ITEM_LANGUAGE => return self.boot_cycle_lang(1),
                Action::Accept => return self.boot_accept(),
                _ => {}
            },
            _ => {}
        }
        Vec::new()
    }

    fn boot_accept(&mut self) -> Vec<Request> {
        match self.vault.boot.focus {
            ITEM_PASSWORD => {
                self.open_keyboard(Purpose::VaultOpen, Mode::Password, PASSWORD_MAX);
                Vec::new()
            }
            ITEM_LANGUAGE => self.boot_cycle_lang(1),
            ITEM_CONTINUE => {
                // Stateless this session: nothing is written, and the file is left as it is.
                self.vault.boot.error = None;
                self.boot_resolve()
            }
            _ => {
                self.open_confirm(ConfirmKind::DeleteVault);
                Vec::new()
            }
        }
    }

    /// The next (`step` 1) or previous (`step` -1) language on the password screen, in `LANGS` order.
    fn boot_cycle_lang(&mut self, step: i32) -> Vec<Request> {
        let idx = LANGS.iter().position(|l| *l == self.lang).unwrap_or(0) as i32;
        let n = LANGS.len() as i32;
        let next = LANGS[(idx + step).rem_euclid(n) as usize];
        self.boot_language(next)
    }

    /// A language chosen on the first screen: it is applied and saved as the preference. On the picker it is the
    /// last step; on the password screen it stays until the vault opens (which restores its own). Moonlight is told
    /// too, so its menus follow the choice.
    pub(in crate::core) fn boot_language(&mut self, lang: &str) -> Vec<Request> {
        self.lang = lang.to_string();
        let picker = self.vault.boot.gate == Gate::Language;
        let mut requests = self.save_request();
        requests.push(Request::SetLanguage(self.lang.clone()));
        if picker {
            requests.extend(self.boot_done());
        }
        requests
    }

    /// The password keyboard was confirmed. An empty password is refused (the keyboard stays, marked); anything else
    /// asks the owner to open the file.
    pub(in crate::core) fn boot_typed(&mut self, text: String) -> Vec<Request> {
        if text.is_empty() {
            self.mark_keyboard_invalid();
            return Vec::new();
        }
        self.close_keyboard();
        self.vault.boot.busy = true;
        self.vault.boot.error = None;
        self.vault_send_open(Secret::new(text))
    }

    /// The delete was confirmed on the password screen: the owner removes the file; the answer is a refresh.
    pub(in crate::core) fn boot_delete_request(&mut self) -> Vec<Request> {
        self.vault.boot.busy = true;
        self.vault.boot.error = None;
        self.vault_delete()
    }
}
