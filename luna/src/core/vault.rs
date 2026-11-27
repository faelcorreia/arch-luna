//! The vault in the core: the state of `conf.tar.enc` as the owner last reported it (`None`, `Locked`, `Open` once this
//! session opened or saved it, `Unavailable` with its reason), and the last failure, for the screens of item 18. A
//! successful open asks the network and Bluetooth owners to reload what was restored. Pure: the owner does the I/O.
//! Tests in `core/vault/tests.rs`.

use super::types::{Event, Request, VaultError, VaultState};
use super::Core;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VaultView {
    state: VaultState,
    last_error: Option<VaultError>,
}

impl VaultView {
    pub fn state(&self) -> VaultState {
        self.state
    }

    /// The reason of the last failed operation, until the next one succeeds.
    pub fn last_error(&self) -> Option<VaultError> {
        self.last_error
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
                self.vault.last_error = None;
                self.vault.state = match (state, self.vault.state) {
                    (VaultState::Locked, VaultState::Open) => VaultState::Open,
                    (next, _) => next,
                };
                Vec::new()
            }
            Event::VaultOpened(Ok(())) => {
                self.vault.state = VaultState::Open;
                self.vault.last_error = None;
                vec![Request::NetReloadConnections, Request::BtRestart]
            }
            Event::VaultOpened(Err(e)) | Event::VaultFailed(e) => {
                self.vault.last_error = Some(e);
                Vec::new()
            }
            Event::SettingsSaved => {
                self.vault.state = VaultState::Open;
                self.vault.last_error = None;
                Vec::new()
            }
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests;
