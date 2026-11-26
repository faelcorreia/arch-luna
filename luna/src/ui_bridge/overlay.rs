//! Overlay on the drawing side: the menu's focus, and whether the menu is what the window shows. The screens opened
//! from it (Audio, Display, Bluetooth) draw themselves. `ui/screens/overlay.slint` reads the numbers.

use super::MainWindow;
use crate::core::Core;

pub fn draw(w: &MainWindow, core: &Core) {
    w.set_overlay_open(core.overlay_menu_open());
    w.set_overlay_focus(core.overlay_focus() as i32);
}
