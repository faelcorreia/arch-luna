//! The vault in the core: the state of `conf.tar.enc` as the owner last reported it (`None`, `Locked`, `Open` once this
//! session opened or saved it, `Unavailable` with its reason), the password of this session (kept once it opened,
//! was created or was checked; a `Secret`, wiped on drop), the saves in flight (one at a time), the autosave, Power off
//! waiting for its save, and the last failure. A successful open asks the network and Bluetooth owners to reload what
//! was restored, and the preferences to be read again. The first screen is `vault/boot.rs`, Settings > Save settings is
//! `vault/save.rs`. Pure: the owner does the I/O. Tests in `core/vault/tests.rs`.

pub mod boot;
pub mod save;

use super::types::{Event, Request, Secret, VaultError, VaultState};
use super::Core;
use std::time::Duration;

/// Longest password the keyboard takes.
pub const PASSWORD_MAX: usize = 128;
/// The autosave waits this long after the last change: a burst of changes is one save.
pub const AUTOSAVE_DEBOUNCE: Duration = Duration::from_secs(3);

/// What the last request to the owner was, so its answer is read in the right place.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Op {
    #[default]
    Idle,
    Refresh,
    Open,
    Check,
    Save,
    Delete,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VaultView {
    state: VaultState,
    /// The owner has answered a refresh, so `state` is what it read. Until then (a refresh that failed at boot),
    /// Save settings reads the state first, and a first save never writes over a file it has not seen.
    known: bool,
    last_error: Option<VaultError>,
    /// The partition the file is on and its layout (`/dev/sdb1 (LUNADATA)`), when the locator found one.
    place: Option<String>,
    /// The password of this session. Set once an open, a create or a check succeeded.
    password: Option<Secret>,
    /// The password sent with the request in flight; it becomes `password` when the owner answers with success.
    pending: Option<Secret>,
    op: Op,
    /// A save is on the owner's queue. At most one at a time.
    in_flight: bool,
    /// A save asked while one was in flight: sent when that one ends.
    queued: Option<Secret>,
    /// The autosave is due at this clock time (the debounce of the last change).
    autosave_at: Option<Duration>,
    /// Power off waits for its save: the computer goes off once the file is written.
    power_wait: bool,
    /// The save before Power off failed: the Power tab says so, and the computer stays on.
    power_failed: bool,
    boot: boot::BootState,
    save: save::SaveState,
}

impl VaultView {
    pub fn state(&self) -> VaultState {
        self.state
    }

    /// The reason of the last failed operation, until the next one succeeds.
    pub fn last_error(&self) -> Option<VaultError> {
        self.last_error
    }

    /// Where the file is, when the owner found the storage.
    pub fn place(&self) -> Option<&str> {
        self.place.as_deref()
    }

    /// Whether this session holds the password (the autosave runs only then).
    pub fn has_password(&self) -> bool {
        self.password.is_some()
    }

    /// The last Power off did not happen because its save failed.
    pub fn power_failed(&self) -> bool {
        self.power_failed
    }

    pub fn boot(&self) -> &boot::BootState {
        &self.boot
    }

    pub fn save(&self) -> &save::SaveState {
        &self.save
    }
}

impl Core {
    pub fn vault(&self) -> &VaultView {
        &self.vault
    }

    /// Routes the owner's answers. `Locked` from a read does not undo `Open`: the file is still there, and this session
    /// already has the password (`Open` ends only with a delete, which reads back `None`).
    pub(super) fn apply_vault_event(&mut self, event: Event) -> Vec<Request> {
        match event {
            Event::Vault(state) => {
                self.vault.known = true;
                self.vault.last_error = None;
                self.vault.state = match (state, self.vault.state) {
                    (VaultState::Locked, VaultState::Open) => VaultState::Open,
                    (next, _) => next,
                };
                if self.vault.op == Op::Refresh || self.vault.op == Op::Delete {
                    self.vault.op = Op::Idle;
                }
                if !matches!(self.vault.state, VaultState::Locked | VaultState::Open) {
                    // No file (or no storage): nothing to save to, so no password is kept for it.
                    self.vault.password = None;
                    self.vault.place = None;
                }
                let mut requests = self.boot_vault_state(state);
                requests.extend(self.save_refreshed());
                requests
            }
            Event::VaultPlace(place) => {
                self.vault.place = Some(place);
                Vec::new()
            }
            Event::VaultOpened(Ok(())) => {
                self.vault.op = Op::Idle;
                self.vault.password = self.vault.pending.take();
                self.vault.state = VaultState::Open;
                self.vault.last_error = None;
                let mut requests = vec![Request::NetReloadConnections, Request::BtRestart, Request::RefreshHosts, Request::PrefsRefresh];
                requests.extend(self.boot_opened());
                requests
            }
            Event::VaultOpened(Err(e)) => {
                self.vault.op = Op::Idle;
                self.vault.pending = None;
                self.vault.last_error = Some(e);
                self.boot_open_failed(e)
            }
            Event::VaultChecked(Ok(())) => {
                self.vault.op = Op::Idle;
                self.vault.last_error = None;
                let password = self.vault.pending.take();
                self.save_checked(password)
            }
            Event::VaultChecked(Err(e)) => {
                self.vault.op = Op::Idle;
                self.vault.pending = None;
                self.vault.last_error = Some(e);
                self.save_check_failed(e);
                Vec::new()
            }
            Event::VaultFailed(e) => self.vault_failed(e),
            Event::SettingsSaved => self.vault_saved(),
            _ => Vec::new(),
        }
    }

    /// A request that the owner could not do. The reason is kept; the screen that asked shows it.
    fn vault_failed(&mut self, e: VaultError) -> Vec<Request> {
        let op = std::mem::take(&mut self.vault.op);
        self.vault.last_error = Some(e);
        self.vault.pending = None;
        match op {
            Op::Save => {
                self.vault.in_flight = false;
                if self.vault.power_wait {
                    self.vault.power_wait = false;
                    self.vault.power_failed = true;
                }
                self.save_failed();
                // A save asked meanwhile is newer than the one that failed: it goes on.
                match self.vault.queued.take() {
                    Some(password) => self.start_save(password),
                    None => Vec::new(),
                }
            }
            Op::Open | Op::Delete => self.boot_open_failed(e),
            Op::Refresh => {
                self.save_refresh_failed(e);
                self.boot_refresh_failed()
            }
            Op::Check => {
                self.save_check_failed(e);
                Vec::new()
            }
            Op::Idle => Vec::new(),
        }
    }

    /// The owner wrote the file: this session holds the password, a Power off goes on, a queued save starts.
    fn vault_saved(&mut self) -> Vec<Request> {
        self.vault.op = Op::Idle;
        self.vault.in_flight = false;
        self.vault.state = VaultState::Open;
        self.vault.last_error = None;
        if let Some(password) = self.vault.pending.take() {
            self.vault.password = Some(password);
        }
        self.save_saved();
        if let Some(password) = self.vault.queued.take() {
            return self.start_save(password);
        }
        if self.vault.power_wait {
            self.vault.power_wait = false;
            return vec![Request::PowerOff];
        }
        Vec::new()
    }

    /// Writes the settings with this password. One save at a time: a save asked while one runs waits for it.
    pub(super) fn start_save(&mut self, password: Secret) -> Vec<Request> {
        if self.vault.in_flight {
            self.vault.queued = Some(password);
            return Vec::new();
        }
        self.vault.in_flight = true;
        self.vault.op = Op::Save;
        self.vault.autosave_at = None;
        self.vault.pending = Some(password.clone());
        // A save with no file in view is the first one: the owner refuses it if the file is there after all.
        let create = self.vault.state == VaultState::None;
        vec![Request::VaultSave { password, create }]
    }

    /// A change to the settings (a pairing, a Wi-Fi or Bluetooth pairing, a preference). With the password in memory
    /// the autosave is due after the debounce; each new change moves it.
    pub(super) fn config_changed(&mut self) {
        if self.vault.password.is_some() {
            self.vault.autosave_at = Some(self.clock + AUTOSAVE_DEBOUNCE);
        }
    }

    /// Called by the loop on each tick: the first screen's wait, and the autosave when it is due and no save runs.
    /// Empty most of the time.
    pub fn vault_tick(&mut self) -> Vec<Request> {
        let mut requests = self.boot_wait_expired();
        let due = self.vault.autosave_at.is_some_and(|at| at <= self.clock);
        if !due || self.vault.in_flight {
            return requests;
        }
        match self.vault.password.clone() {
            Some(password) => requests.extend(self.start_save(password)),
            None => self.vault.autosave_at = None,
        }
        requests
    }

    /// Asks the owner to delete the vault (the confirmed "Delete saved settings"). No password.
    pub(super) fn vault_delete(&mut self) -> Vec<Request> {
        self.vault.op = Op::Delete;
        self.vault.last_error = None;
        vec![Request::VaultDelete]
    }

    /// Power off (Power tab or overlay, confirmed): with a password in memory the settings are written first, and
    /// the computer goes off when the owner answers. Without one (no vault, or continued without it), it goes now.
    pub(super) fn power_off_now(&mut self) -> Vec<Request> {
        self.vault.power_failed = false;
        match self.vault.password.clone() {
            None => vec![Request::PowerOff],
            Some(password) => {
                self.vault.power_wait = true;
                self.start_save(password)
            }
        }
    }

    /// Power off after a failed save, confirmed by the user who was told it failed: the settings stay as they were on
    /// the stick, and the computer goes off now. No save is asked.
    pub(super) fn power_off_unsaved(&mut self) -> Vec<Request> {
        self.vault.power_failed = false;
        self.vault.power_wait = false;
        vec![Request::PowerOff]
    }

    /// Asks the owner to open the file with a password the user typed (the first screen and the save check).
    pub(super) fn vault_send_open(&mut self, password: Secret) -> Vec<Request> {
        self.vault.op = Op::Open;
        self.vault.last_error = None;
        self.vault.pending = Some(password.clone());
        vec![Request::VaultOpen { password }]
    }

    /// Asks the owner to check a password (decrypt only).
    pub(super) fn vault_send_check(&mut self, password: Secret) -> Vec<Request> {
        self.vault.op = Op::Check;
        self.vault.pending = Some(password.clone());
        vec![Request::VaultCheck { password }]
    }

    /// Asks the owner for the vault's state. The op is set first, so the answer (or a failure) is read in the right place.
    pub(super) fn vault_refresh_request(&mut self) -> Vec<Request> {
        self.vault.op = Op::Refresh;
        vec![Request::VaultRefresh]
    }

    /// At start: the first screen waits for the stick's answer, which decides it (`vault/boot.rs`). The loop sends these
    /// requests before it runs.
    pub fn vault_start(&mut self) -> Vec<Request> {
        self.vault.boot.start_wait(self.clock);
        self.vault_refresh_request()
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod flow_tests;
#[cfg(test)]
mod save_tests;
