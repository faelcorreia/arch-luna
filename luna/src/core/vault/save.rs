//! Settings > Save settings (item 18). The explanation comes first: what is saved, that it is encrypted with a password
//! and cannot be recovered without it, and which stick it goes to (the locator's partition). Then the password the case
//! needs: none (this session holds it), the current one (a file with no password in memory; it is checked before
//! anything is written), or a new one typed twice (equal and not empty). A row with no storage is disabled (`open`
//! does nothing). Pure: the keyboard is opened and closed here, the owner's answers come through `vault.rs`.
//! Tests in `core/vault/tests.rs`.

use super::PASSWORD_MAX;
use crate::core::{Action, Core, Mode, Purpose, Request, Secret, VaultError, VaultState};

/// Explanation (items: Continue, Cancel), busy while the save runs, or closed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Closed,
    Explain,
    Busy,
}

/// The password the save needs, decided when Continue is taken.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Need {
    #[default]
    Nothing,
    Create,
    Current,
}

/// Why the last try did not save. The text is translated in the `.slint` files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveError {
    /// The second password is not the first.
    Mismatch,
    Empty,
    WrongPassword,
    /// The owner could not write (mount, I/O).
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SaveState {
    phase: Phase,
    focus: usize,
    need: Need,
    error: Option<SaveError>,
    /// The first password of a new one; the repeat is checked against it.
    first: Option<Secret>,
    /// Continue found the stick's state unknown: it is read first, and the save goes on from its answer.
    refreshing: bool,
}

pub const ITEM_CONTINUE: usize = 0;
pub const ITEM_CANCEL: usize = 1;

impl SaveState {
    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn focus(&self) -> usize {
        self.focus
    }

    pub fn need(&self) -> Need {
        self.need
    }

    pub fn error(&self) -> Option<SaveError> {
        self.error
    }
}

impl Core {
    pub(in crate::core) fn save_open(&self) -> bool {
        self.vault.save.phase != Phase::Closed
    }

    /// Settings row 9: the explanation. Nothing opens when the storage is unavailable (the row says why).
    pub(in crate::core) fn open_save(&mut self) -> Vec<Request> {
        if matches!(self.vault.state, VaultState::Unavailable(_)) {
            return Vec::new();
        }
        self.vault.save = SaveState { phase: Phase::Explain, ..SaveState::default() };
        Vec::new()
    }

    /// Routes the controls to the explanation. Busy takes nothing but waits.
    pub(in crate::core) fn apply_save(&mut self, action: Action) -> Vec<Request> {
        if self.vault.save.phase != Phase::Explain || self.vault.save.refreshing {
            return Vec::new();
        }
        match action {
            Action::Up | Action::Left => self.vault.save.focus = ITEM_CONTINUE,
            Action::Down | Action::Right => self.vault.save.focus = ITEM_CANCEL,
            Action::Back => self.close_save(),
            Action::Accept => {
                if self.vault.save.focus == ITEM_CONTINUE {
                    return self.save_continue();
                }
                self.close_save();
            }
            _ => {}
        }
        Vec::new()
    }

    fn close_save(&mut self) {
        self.vault.save = SaveState::default();
    }

    /// Continue: the password the case needs, or straight to the save when this session holds one.
    fn save_continue(&mut self) -> Vec<Request> {
        self.vault.save.error = None;
        if !self.vault.known {
            // The stick was never read (its first refresh failed): the state comes first, so a file is not taken for none.
            self.vault.save.refreshing = true;
            return self.vault_refresh_request();
        }
        match (self.vault.state, self.vault.password.is_some()) {
            (VaultState::Unavailable(_), _) => Vec::new(),
            (VaultState::None, _) => {
                self.vault.save.need = Need::Create;
                self.open_keyboard(Purpose::VaultNew, Mode::Password, PASSWORD_MAX);
                Vec::new()
            }
            (_, true) => {
                self.vault.save.need = Need::Nothing;
                self.vault.save.phase = Phase::Busy;
                match self.vault.password.clone() {
                    Some(password) => self.start_save(password),
                    None => Vec::new(),
                }
            }
            (_, false) => {
                self.vault.save.need = Need::Current;
                self.open_keyboard(Purpose::VaultCurrent, Mode::Password, PASSWORD_MAX);
                Vec::new()
            }
        }
    }

    /// A password keyboard of the save was confirmed. An empty one is refused (the keyboard stays, marked).
    pub(in crate::core) fn save_typed(&mut self, purpose: Purpose, text: String) -> Vec<Request> {
        if text.is_empty() {
            self.mark_keyboard_invalid();
            self.vault.save.error = Some(SaveError::Empty);
            return Vec::new();
        }
        match purpose {
            Purpose::VaultNew => {
                self.vault.save.first = Some(Secret::new(text));
                self.open_keyboard(Purpose::VaultRepeat, Mode::Password, PASSWORD_MAX);
                Vec::new()
            }
            Purpose::VaultRepeat => {
                let first = self.vault.save.first.take();
                if first.as_ref().map(Secret::expose) != Some(text.as_str()) {
                    // Not the same: the first one is typed again, with the reason kept for the screen.
                    self.open_keyboard(Purpose::VaultNew, Mode::Password, PASSWORD_MAX);
                    self.mark_keyboard_invalid();
                    self.vault.save.error = Some(SaveError::Mismatch);
                    return Vec::new();
                }
                self.close_keyboard();
                self.vault.save.phase = Phase::Busy;
                self.start_save(Secret::new(text))
            }
            _ => {
                // VaultCurrent: checked before anything is written.
                self.close_keyboard();
                self.vault.save.phase = Phase::Busy;
                self.vault_send_check(Secret::new(text))
            }
        }
    }

    /// The state was read for a Continue that waited on it: the save goes on from there.
    pub(in crate::core) fn save_refreshed(&mut self) -> Vec<Request> {
        if !self.vault.save.refreshing {
            return Vec::new();
        }
        self.vault.save.refreshing = false;
        self.save_continue()
    }

    /// The read for a Continue failed: the explanation shows why, and nothing is written.
    pub(in crate::core) fn save_refresh_failed(&mut self, e: VaultError) {
        if self.vault.save.refreshing {
            self.vault.save.refreshing = false;
            self.save_check_failed(e);
        }
    }

    /// The keyboard was cancelled on a save step: back to the explanation.
    pub(in crate::core) fn save_typing_cancelled(&mut self) {
        if self.vault.save.phase == Phase::Closed {
            return;
        }
        self.vault.save.first = None;
        self.vault.save.phase = Phase::Explain;
        self.vault.save.focus = ITEM_CONTINUE;
    }

    /// The current password checked out: the save goes on with it.
    pub(in crate::core) fn save_checked(&mut self, password: Option<Secret>) -> Vec<Request> {
        match password {
            Some(password) => self.start_save(password),
            None => Vec::new(),
        }
    }

    /// The check failed: back to the explanation, with the reason.
    pub(in crate::core) fn save_check_failed(&mut self, e: VaultError) {
        self.vault.save.phase = Phase::Explain;
        self.vault.save.error = Some(match e {
            VaultError::WrongPassword => SaveError::WrongPassword,
            _ => SaveError::Failed,
        });
    }

    /// The file was written: the screen closes (the toast says it).
    pub(in crate::core) fn save_saved(&mut self) {
        self.close_save();
    }

    /// The write failed: the explanation shows that nothing was saved.
    pub(in crate::core) fn save_failed(&mut self) {
        if self.vault.save.phase == Phase::Busy {
            self.vault.save.phase = Phase::Explain;
            self.vault.save.error = Some(SaveError::Failed);
        }
    }
}
