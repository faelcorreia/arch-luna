//! The yes-or-no popup on the drawing side (item 18): which question is up (0 none, 1 delete the saved settings,
//! 2 power off) and where the focus is. The text is in `screens/confirm.slint`.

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
    });
}
