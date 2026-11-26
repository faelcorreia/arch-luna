//! Power screen. It has no state of its own yet: the focus and the tab come from the shell in `mod.rs`.
//! The power-off owner (slice 18) will draw here if it needs to.

use super::MainWindow;
use crate::core::Core;

pub fn draw(_w: &MainWindow, _core: &Core) {}
