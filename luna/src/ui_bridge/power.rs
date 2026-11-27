//! Power tab: one row, and a line when the last power off did not happen because the save before it failed (item 18).
//! The focus comes from the shell in `mod.rs`; the confirmation popup is `confirm.rs`.

use super::MainWindow;
use crate::core::Core;

pub fn draw(w: &MainWindow, core: &Core) {
    w.set_power_failed(core.vault().power_failed());
}
