//! The yes-or-no popup on the drawing side (item 18): which question is up (0 none, 1 delete the saved settings,
//! 2 power off), where the focus is, and whether the save before a power off failed. The text is in `screens/confirm.slint`.

use super::{ConfirmInfo, MainWindow};
use crate::core::{ConfirmKind, Core};

pub fn draw(w: &MainWindow, core: &Core) {
    w.set_confirm(ConfirmInfo {
        kind: match core.confirm() {
            None => 0,
            Some(ConfirmKind::DeleteVault) => 1,
            Some(ConfirmKind::PowerOff) => 2,
        },
        yes: core.confirm_yes_focused(),
        // A power off after a failed save: the popup says so, and its button is "Power off without saving".
        failed: core.confirm() == Some(ConfirmKind::PowerOff) && core.vault().power_failed(),
    });
}
