//! Settings screen: the language, the text size, and the values of the Audio and Display rows. The language switch
//! itself is in `mod.rs`.

use super::{MainWindow, Theme};
use crate::core::{Core, DisplayMode};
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
    w.set_lang_index(crate::config::lang_index(lang_code(core)) as i32);
    w.set_scale_pct(core.text_scale() as i32);
    w.set_auto_pad(core.auto_pad());
    w.set_bitrate(core.bitrate() as i32);
    w.global::<Theme>().set_scale(core.text_scale() as f32 / 100.0);
    let audio = core.audio().snapshot().default_sink().map_or(String::new(), |s| s.description.clone());
    w.set_audio_value(audio.into());
    // Display: 0 auto, 1 mirror, 2 extend, 3 only (with its screen's name).
    let (code, name) = match core.display().mode() {
        DisplayMode::Auto => (0, String::new()),
        DisplayMode::Mirror => (1, String::new()),
        DisplayMode::Extend => (2, String::new()),
        DisplayMode::Only(name) => (3, name.clone()),
    };
    w.set_display_code(code);
    w.set_display_name(name.into());
}
