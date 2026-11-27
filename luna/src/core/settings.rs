//! Settings: language, text size and "Pair controllers by themselves" (row 5, on by default). Left/right change a
//! value; Accept on the language toggles it. Each change asks the owner to save the preferences.

use super::types::{DisplayMode, Prefs, Request, Tab};
use super::Core;

/// Valid languages and scales; `config.rs` already filters what comes from disk.
const LANGS: [&str; 2] = ["pt_BR", "en"];
const SCALES: [u32; 3] = [100, 125, 150];
/// Language not set (no prefs yet): the UI shows English. Toggling from here goes to `LANGS[0]`.
const LANG_UNSET: &str = "";

/// Language and scale the core starts with: invalid values fall back to the defaults.
pub(super) fn initial(lang: &str, text_scale: u32) -> (String, u32) {
    let lang = if LANGS.contains(&lang) { lang } else { LANG_UNSET };
    let text_scale = if SCALES.contains(&text_scale) { text_scale } else { SCALES[0] };
    (lang.to_string(), text_scale)
}

impl Core {
    pub fn lang(&self) -> &str {
        &self.lang
    }

    pub fn text_scale(&self) -> u32 {
        self.text_scale
    }

    /// Left/right change the value of the focused item in Settings (language and scale).
    pub(super) fn change_setting(&mut self, i: usize, step: i32) -> Vec<Request> {
        if self.tab != Tab::Settings {
            return Vec::new();
        }
        match i {
            0 => self.toggle_lang(),
            1 => {
                let idx = SCALES.iter().position(|s| *s == self.text_scale).unwrap_or(0) as i32;
                let n = SCALES.len() as i32;
                self.text_scale = SCALES[(idx + step).rem_euclid(n) as usize];
            }
            5 => self.auto_pad = !self.auto_pad,
            _ => return Vec::new(),
        }
        self.save_request()
    }

    /// Accept on item `i` of Settings: the language toggles, the scale advances.
    pub(super) fn activate_setting(&mut self, i: usize) -> Vec<Request> {
        match i {
            0 => {
                self.toggle_lang();
                self.save_request()
            }
            1 | 5 => self.change_setting(i, 1),
            _ => Vec::new(),
        }
    }

    fn toggle_lang(&mut self) {
        let next = if self.lang == LANGS[0] { LANGS[1] } else { LANGS[0] };
        self.lang = next.to_string();
    }

    /// Sets the output and display preferences read at start (`config.rs`); nothing is saved by this.
    pub fn set_output_prefs(&mut self, audio_sink: &str, display_mode: &str, display_output: &str) {
        self.set_sink_pref(audio_sink);
        self.set_display_mode(DisplayMode::from_pref(display_mode, display_output));
    }

    /// Applies the preferences the prefs file holds after a vault restore (no request: the preferences are the file's).
    /// The language and scale are checked as the file is read; the outputs keep the values they started with.
    pub(super) fn apply_prefs(&mut self, prefs: Prefs) {
        if LANGS.contains(&prefs.lang.as_str()) {
            self.lang = prefs.lang;
        }
        if SCALES.contains(&prefs.text_scale) {
            self.text_scale = prefs.text_scale;
        }
        self.auto_pad = prefs.auto_pad;
        self.set_output_prefs(&prefs.audio_sink, &prefs.display_mode, &prefs.display_output);
    }

    /// The preferences request. A preference write is a change too: with the password in memory it autosaves.
    pub(super) fn save_request(&mut self) -> Vec<Request> {
        self.config_changed();
        let (display_mode, display_output) = self.display.mode().to_pref();
        vec![Request::SavePrefs {
            lang: self.lang.clone(),
            text_scale: self.text_scale,
            auto_pad: self.auto_pad,
            audio_sink: self.audio.sink_pref().to_string(),
            display_mode,
            display_output,
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::super::types::Action;
    use super::*;

    /// Settings with the focus on its first item.
    fn on_settings() -> Core {
        let mut c = Core::new("pt_BR", 100);
        c.apply(Action::TabNext);
        c.apply(Action::Down);
        c
    }

    #[test]
    fn starts_on_home_with_valid_values() {
        let c = Core::new("en", 150);
        assert_eq!(c.tab(), Tab::Home);
        assert_eq!((c.lang(), c.text_scale()), ("en", 150));
    }

    #[test]
    fn invalid_values_fall_back_to_default() {
        let c = Core::new("xx", 42);
        assert_eq!((c.lang(), c.text_scale()), ("", 100));
    }

    #[test]
    fn accept_on_language_switches_and_requests_save() {
        let mut c = on_settings();
        let reqs = c.apply(Action::Accept);
        assert_eq!(c.lang(), "en");
        assert_eq!(
            reqs,
            vec![Request::SavePrefs {
                lang: "en".into(),
                text_scale: 100,
                auto_pad: true,
                audio_sink: String::new(),
                display_mode: "auto".into(),
                display_output: String::new(),
            }]
        );
    }

    #[test]
    fn scale_cycles_with_right_and_left() {
        let mut c = on_settings();
        c.apply(Action::Down);
        c.apply(Action::Right);
        assert_eq!(c.text_scale(), 125);
        c.apply(Action::Right);
        c.apply(Action::Right);
        assert_eq!(c.text_scale(), 100);
        c.apply(Action::Left);
        assert_eq!(c.text_scale(), 150);
    }
}
