//! Settings screen: the language and the text size. The language switch itself is in `mod.rs`.

use super::{MainWindow, Theme};
use crate::core::Core;
use slint::ComponentHandle;

/// Language to show. Not set shows English (the source text of the .slint files).
pub fn lang_code(core: &Core) -> &str {
    if core.lang().is_empty() {
        "en"
    } else {
        core.lang()
    }
}

pub fn draw(w: &MainWindow, core: &Core) {
    w.set_lang(lang_code(core).into());
    w.set_scale_pct(core.text_scale() as i32);
    w.set_auto_pad(core.auto_pad());
    w.global::<Theme>().set_scale(core.text_scale() as f32 / 100.0);
}
