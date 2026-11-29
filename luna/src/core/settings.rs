//! Settings: language, text size, "Reconnect known controllers" (row 5, on by default) and Bitrate (row 10, item 22).
//! Left/right change a value; Accept on the language moves to the next one. Each change asks the owner to save the
//! preferences; a language change also asks the Moonlight owner for the `Moonlight.conf` key, and a bitrate change
//! asks it for the bitrate key.

use super::types::{lang_index, DisplayMode, Prefs, Request, Tab, LANGS};
use super::Core;

/// Text sizes; `config.rs` already filters what comes from disk.
const SCALES: [u32; 3] = [100, 125, 150];
/// Settings > Bitrate in Mbps: Auto (0, Moonlight computes it), then the four values the row offers.
const BITRATES: [u32; 5] = [0, 20, 40, 80, 150];
/// Settings row of the Bitrate (last, after Save settings, so the rows before it keep their numbers).
pub(super) const BITRATE_ROW: usize = 10;
/// Language not set (no prefs yet): the UI shows English (index 0 of `LANGS`); Right from there goes to the second.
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

    /// The Bitrate in Mbps (0 Auto).
    pub fn bitrate(&self) -> u32 {
        self.bitrate
    }

    /// Sets the bitrate read at start (`config.rs`, validated there); nothing is saved or written by this.
    pub fn set_bitrate(&mut self, mbps: u32) {
        self.bitrate = if BITRATES.contains(&mbps) { mbps } else { BITRATES[0] };
    }

    /// Left/right change the value of the focused item in Settings (language and scale). The language also tells the
    /// Moonlight owner, so `Moonlight.conf` follows the choice (`Request::SetLanguage`).
    pub(super) fn change_setting(&mut self, i: usize, step: i32) -> Vec<Request> {
        if self.tab != Tab::Settings {
            return Vec::new();
        }
        match i {
            0 => self.cycle_lang(step),
            1 => {
                let idx = SCALES.iter().position(|s| *s == self.text_scale).unwrap_or(0) as i32;
                let n = SCALES.len() as i32;
                self.text_scale = SCALES[(idx + step).rem_euclid(n) as usize];
            }
            5 => self.auto_pad = !self.auto_pad,
            BITRATE_ROW => return self.change_bitrate(step),
            _ => return Vec::new(),
        }
        let mut requests = self.save_request();
        if i == 0 {
            requests.push(Request::SetLanguage(self.lang.clone()));
        }
        requests
    }

    /// Accept on item `i` of Settings: the language moves to the next one, the scale advances.
    pub(super) fn activate_setting(&mut self, i: usize) -> Vec<Request> {
        match i {
            0 => {
                self.cycle_lang(1);
                let mut requests = self.save_request();
                requests.push(Request::SetLanguage(self.lang.clone()));
                requests
            }
            1 | 5 | BITRATE_ROW => self.change_setting(i, 1),
            _ => Vec::new(),
        }
    }

    /// Settings > Bitrate: the next or previous value. Nothing changes during a stream (the value applies to the next
    /// one); the Moonlight owner gets the new key with the preferences.
    fn change_bitrate(&mut self, step: i32) -> Vec<Request> {
        if self.playing.is_some() {
            return Vec::new();
        }
        let idx = BITRATES.iter().position(|b| *b == self.bitrate).unwrap_or(0) as i32;
        let n = BITRATES.len() as i32;
        self.bitrate = BITRATES[(idx + step).rem_euclid(n) as usize];
        let mut reqs = self.save_request();
        reqs.push(Request::SetBitrate(self.bitrate));
        reqs
    }

    /// The next (`step` 1) or previous (`step` -1) language of `LANGS`, in the selector's order. Not set counts as the
    /// first one (English), so Right from there goes to the second.
    fn cycle_lang(&mut self, step: i32) {
        let idx = lang_index(&self.lang) as i32;
        let n = LANGS.len() as i32;
        self.lang = LANGS[(idx + step).rem_euclid(n) as usize].to_string();
    }

    /// Sets the output and display preferences read at start (`config.rs`); nothing is saved by this.
    pub fn set_output_prefs(&mut self, audio_sink: &str, display_mode: &str, display_output: &str) {
        self.set_sink_pref(audio_sink);
        self.set_display_mode(DisplayMode::from_pref(display_mode, display_output));
    }

    /// Applies the preferences the prefs file holds after a vault restore (no request: the preferences are the file's).
    /// The language and scale are checked as the file is read; the outputs keep the values they started with. The
    /// bitrate goes to `Moonlight.conf` again: a restored conf may hold another value (or the old fixed one).
    pub(super) fn apply_prefs(&mut self, prefs: Prefs) -> Vec<Request> {
        if LANGS.contains(&prefs.lang.as_str()) {
            self.lang = prefs.lang;
        }
        if SCALES.contains(&prefs.text_scale) {
            self.text_scale = prefs.text_scale;
        }
        self.auto_pad = prefs.auto_pad;
        self.set_bitrate(prefs.bitrate);
        self.set_output_prefs(&prefs.audio_sink, &prefs.display_mode, &prefs.display_output);
        vec![Request::SetBitrate(self.bitrate), Request::SetLanguage(self.lang.clone())]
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
            bitrate: self.bitrate,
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
        assert_eq!(c.lang(), "es", "the next one after Português (Brasil)");
        assert_eq!(
            reqs,
            vec![
                Request::SavePrefs {
                    lang: "es".into(),
                    text_scale: 100,
                    auto_pad: true,
                    audio_sink: String::new(),
                    display_mode: "auto".into(),
                    display_output: String::new(),
                    bitrate: 0,
                },
                Request::SetLanguage("es".into()),
            ]
        );
    }

    #[test]
    fn all_eight_languages_cycle_with_right_left_and_wrap() {
        let mut c = on_settings();
        let mut seen = vec!["pt_BR".to_string()];
        for _ in 0..(LANGS.len() - 1) {
            let requests = c.apply(Action::Right);
            seen.push(c.lang().to_string());
            assert!(requests.iter().any(|r| matches!(r, Request::SetLanguage(_))), "the owner hears it");
        }
        assert_eq!(seen, vec!["pt_BR", "es", "ru", "de", "fr", "pl", "tr", "en"]);
        c.apply(Action::Right);
        assert_eq!(c.lang(), "pt_BR", "after the last comes the first");
        c.apply(Action::Left);
        assert_eq!(c.lang(), "en", "and back the other way");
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

    /// Settings with the focus on the Bitrate row (item 10).
    fn on_bitrate() -> Core {
        let mut c = on_settings();
        for _ in 0..BITRATE_ROW {
            c.apply(Action::Down);
        }
        c
    }

    #[test]
    fn bitrate_cycles_auto_20_40_80_150_and_back() {
        let mut c = on_bitrate();
        assert_eq!(c.bitrate(), 0);
        let reqs = c.apply(Action::Right);
        assert_eq!(c.bitrate(), 20);
        assert_eq!(reqs.last(), Some(&Request::SetBitrate(20)));
        c.apply(Action::Right);
        c.apply(Action::Right);
        c.apply(Action::Right);
        assert_eq!(c.bitrate(), 150);
        c.apply(Action::Right);
        assert_eq!(c.bitrate(), 0, "Auto after 150");
        c.apply(Action::Left);
        assert_eq!(c.bitrate(), 150);
    }

    #[test]
    fn accept_on_the_bitrate_row_moves_to_the_next_value() {
        let mut c = on_bitrate();
        c.apply(Action::Accept);
        assert_eq!(c.bitrate(), 20);
    }

    #[test]
    fn the_bitrate_does_not_change_during_a_stream() {
        let mut c = on_bitrate();
        c.playing = Some("Desktop".into());
        assert!(c.apply(Action::Right).is_empty());
        assert_eq!(c.bitrate(), 0);
    }

    #[test]
    fn a_bitrate_only_change_sends_no_key_for_other_rows() {
        let mut c = on_settings();
        let reqs = c.apply(Action::Right);
        assert!(!reqs.iter().any(|r| matches!(r, Request::SetBitrate(_))));
    }

    #[test]
    fn prefs_after_a_restore_send_the_bitrate_again() {
        let mut c = on_settings();
        c.set_bitrate(7);
        assert_eq!(c.bitrate(), 0, "a value outside the list is Auto");
        let reqs = c.apply_prefs(Prefs {
            lang: "en".into(),
            text_scale: 100,
            auto_pad: true,
            audio_sink: String::new(),
            display_mode: "auto".into(),
            display_output: String::new(),
            bitrate: 80,
        });
        assert_eq!(c.bitrate(), 80);
        assert_eq!(reqs, vec![Request::SetBitrate(80), Request::SetLanguage("en".into())]);
    }
}
