//! The vault on the drawing side (item 18): the first screen (`screens/boot.slint`) and the vault's state and place,
//! read by Settings row 9 (`screens/settings.slint`) and the System screen. The codes are the core's, mapped here;
//! the text is in the `.slint` files.

use super::{BootInfo, MainWindow, VaultInfo};
use crate::core::{Core, Gate, VaultError, VaultState, VaultWhy};

/// `Core::VaultState` as the `.slint` files read it: 0 none, 1 locked, 2 open, 3 no boot device, 4 no partition.
pub fn vault_code(state: VaultState) -> i32 {
    match state {
        VaultState::None => 0,
        VaultState::Locked => 1,
        VaultState::Open => 2,
        VaultState::Unavailable(VaultWhy::NoBootDevice) => 3,
        VaultState::Unavailable(VaultWhy::NoPersistentStorage) => 4,
    }
}

/// The first screen: 0 done, 1 password, 2 language picker, 3 waiting (blank). Error: 0 none, 1 wrong password, 2 other.
pub fn draw(w: &MainWindow, core: &Core) {
    let vault = core.vault();
    let boot = vault.boot();
    w.set_boot(BootInfo {
        gate: match boot.gate() {
            Gate::Done => 0,
            Gate::Password => 1,
            Gate::Language => 2,
            Gate::Waiting => 3,
        },
        focus: boot.focus() as i32,
        error: match boot.error() {
            None => 0,
            Some(VaultError::WrongPassword) => 1,
            Some(_) => 2,
        },
        busy: boot.busy(),
    });
    w.set_vault(VaultInfo { code: vault_code(vault.state()), place: vault.place().unwrap_or("").into() });
}
