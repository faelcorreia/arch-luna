//! Core: UI state, screens and intents. Pure: no I/O, no slint, no Command, no D-Bus.
//! Effect requests leave as `Request`; `main.rs` wires the owners that execute them.

/// Input intent (see the input layer table in ARCH.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Up,
    Down,
    Left,
    Right,
    Accept,
    Back,
    TabPrev,
    TabNext,
    Menu,
}

impl Action {
    /// Code sent by Slint (fixed order, same as the comment in `ui/app.slint`).
    pub fn from_code(code: i32) -> Option<Action> {
        Some(match code {
            0 => Action::Up,
            1 => Action::Down,
            2 => Action::Left,
            3 => Action::Right,
            4 => Action::Accept,
            5 => Action::Back,
            6 => Action::TabPrev,
            7 => Action::TabNext,
            8 => Action::Menu,
            _ => return None,
        })
    }
}

/// Screen tabs. The order is Slint's (`aba`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Home,
    Settings,
    Power,
}

impl Tab {
    const ALL: [Tab; 3] = [Tab::Home, Tab::Settings, Tab::Power];

    pub fn index(self) -> i32 {
        Tab::ALL.iter().position(|t| *t == self).unwrap_or(0) as i32
    }

    /// How many focusable items the tab has (Home has none yet).
    fn items(self) -> usize {
        match self {
            Tab::Home => 0,
            Tab::Settings => 2,
            Tab::Power => 1,
        }
    }
}

/// Request to the effect owner. The core never executes; it only asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Preferences changed: `config.rs` writes them (atomic write).
    SavePrefs { lang: String, text_scale: u32 },
    /// Power-off intent. No effect until the owner `effects/power.rs` exists.
    PowerOff,
}

/// Valid languages and scales; `config.rs` already filters what comes from disk.
const LANGS: [&str; 2] = ["pt_BR", "en"];
const SCALES: [u32; 3] = [100, 125, 150];
/// Language not set (no prefs yet): the UI shows English. Toggling from here goes to `LANGS[0]`.
const LANG_UNSET: &str = "";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Core {
    tab: Tab,
    focus: usize,
    lang: String,
    text_scale: u32,
    // Stream and overlay state: there is no stream yet (slice 10); the overlay only opens while one runs.
    stream_running: bool,
    overlay_open: bool,
    pads: usize,
}

impl Core {
    pub fn new(lang: &str, text_scale: u32) -> Core {
        let lang = if LANGS.contains(&lang) { lang } else { LANG_UNSET };
        let text_scale = if SCALES.contains(&text_scale) { text_scale } else { SCALES[0] };
        Core {
            tab: Tab::Home,
            focus: 0,
            lang: lang.to_string(),
            text_scale,
            stream_running: false,
            overlay_open: false,
            pads: 0,
        }
    }

    pub fn tab(&self) -> Tab {
        self.tab
    }

    pub fn focus(&self) -> usize {
        self.focus
    }

    pub fn lang(&self) -> &str {
        &self.lang
    }

    pub fn text_scale(&self) -> u32 {
        self.text_scale
    }

    /// Connected gamepads (hotplug). No effect on screen yet.
    #[allow(dead_code)] // read by the overlay screen (slice 16)
    pub fn pads(&self) -> usize {
        self.pads
    }

    pub fn set_pads(&mut self, n: usize) {
        self.pads = n;
    }

    /// The overlay can only be requested while a stream runs. The bridge forwards this to input.
    pub fn overlay_armed(&self) -> bool {
        self.stream_running
    }

    #[allow(dead_code)] // the stream (slice 10) toggles this
    pub fn set_stream_running(&mut self, on: bool) {
        self.stream_running = on;
        if !on {
            self.overlay_open = false;
        }
    }

    #[allow(dead_code)] // read by the overlay screen (slice 16)
    pub fn overlay_open(&self) -> bool {
        self.overlay_open
    }

    /// Select+Start held: does nothing without a running stream.
    pub fn overlay_requested(&mut self) -> Vec<Request> {
        if self.stream_running {
            self.overlay_open = true;
        }
        Vec::new()
    }

    /// Applies an action and returns the effect requests it generated.
    pub fn apply(&mut self, action: Action) -> Vec<Request> {
        match action {
            Action::Up => self.focus = self.focus.saturating_sub(1),
            Action::Down => {
                let last = self.tab.items().saturating_sub(1);
                self.focus = (self.focus + 1).min(last);
            }
            Action::TabPrev => self.switch_tab(-1),
            Action::TabNext => self.switch_tab(1),
            Action::Back => self.switch_to(Tab::Home),
            Action::Left => return self.change_setting(-1),
            Action::Right => return self.change_setting(1),
            Action::Accept => return self.activate(),
            Action::Menu => {}
        }
        Vec::new()
    }

    fn switch_tab(&mut self, step: i32) {
        let n = Tab::ALL.len() as i32;
        let idx = (self.tab.index() + step).rem_euclid(n) as usize;
        self.switch_to(Tab::ALL[idx]);
    }

    fn switch_to(&mut self, tab: Tab) {
        self.tab = tab;
        self.focus = 0;
    }

    /// Left/right change the value of the focused item in Settings (language and scale).
    fn change_setting(&mut self, step: i32) -> Vec<Request> {
        if self.tab != Tab::Settings {
            return Vec::new();
        }
        match self.focus {
            0 => self.toggle_lang(),
            1 => {
                let i = SCALES.iter().position(|s| *s == self.text_scale).unwrap_or(0) as i32;
                let n = SCALES.len() as i32;
                self.text_scale = SCALES[(i + step).rem_euclid(n) as usize];
            }
            _ => return Vec::new(),
        }
        self.save_request()
    }

    fn activate(&mut self) -> Vec<Request> {
        match (self.tab, self.focus) {
            (Tab::Settings, 0) => {
                self.toggle_lang();
                self.save_request()
            }
            (Tab::Settings, 1) => self.change_setting(1),
            (Tab::Power, 0) => vec![Request::PowerOff],
            _ => Vec::new(),
        }
    }

    fn toggle_lang(&mut self) {
        let next = if self.lang == LANGS[0] { LANGS[1] } else { LANGS[0] };
        self.lang = next.to_string();
    }

    fn save_request(&self) -> Vec<Request> {
        vec![Request::SavePrefs { lang: self.lang.clone(), text_scale: self.text_scale }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn tabs_cycle_and_reset_focus() {
        let mut c = Core::new("pt_BR", 100);
        c.apply(Action::TabNext);
        assert_eq!(c.tab(), Tab::Settings);
        c.apply(Action::Down);
        assert_eq!(c.focus(), 1);
        c.apply(Action::TabPrev);
        assert_eq!((c.tab(), c.focus()), (Tab::Home, 0));
        c.apply(Action::TabPrev);
        assert_eq!(c.tab(), Tab::Power);
    }

    #[test]
    fn focus_stays_inside_the_tab() {
        let mut c = Core::new("pt_BR", 100);
        c.apply(Action::Down);
        assert_eq!(c.focus(), 0, "Home has no focusable item");
        c.apply(Action::TabNext);
        for _ in 0..5 {
            c.apply(Action::Down);
        }
        assert_eq!(c.focus(), 1);
        c.apply(Action::Up);
        c.apply(Action::Up);
        assert_eq!(c.focus(), 0);
    }

    #[test]
    fn accept_on_language_switches_and_requests_save() {
        let mut c = Core::new("pt_BR", 100);
        c.apply(Action::TabNext);
        let reqs = c.apply(Action::Accept);
        assert_eq!(c.lang(), "en");
        assert_eq!(reqs, vec![Request::SavePrefs { lang: "en".into(), text_scale: 100 }]);
    }

    #[test]
    fn scale_cycles_with_right_and_left() {
        let mut c = Core::new("pt_BR", 100);
        c.apply(Action::TabNext);
        c.apply(Action::Down);
        c.apply(Action::Right);
        assert_eq!(c.text_scale(), 125);
        c.apply(Action::Right);
        c.apply(Action::Right);
        assert_eq!(c.text_scale(), 100);
        c.apply(Action::Left);
        assert_eq!(c.text_scale(), 150);
    }

    #[test]
    fn power_off_only_emits_intent() {
        let mut c = Core::new("pt_BR", 100);
        c.apply(Action::TabNext);
        c.apply(Action::TabNext);
        assert!(c.apply(Action::Accept) == vec![Request::PowerOff]);
    }

    #[test]
    fn back_goes_to_home() {
        let mut c = Core::new("pt_BR", 100);
        c.apply(Action::TabNext);
        c.apply(Action::Down);
        c.apply(Action::Back);
        assert_eq!((c.tab(), c.focus()), (Tab::Home, 0));
    }

    #[test]
    fn overlay_only_opens_with_stream_running() {
        let mut c = Core::new("pt_BR", 100);
        assert!(!c.overlay_armed());
        c.overlay_requested();
        assert!(!c.overlay_open(), "without a stream the request is ignored");
        c.set_stream_running(true);
        assert!(c.overlay_armed());
        c.overlay_requested();
        assert!(c.overlay_open());
        c.set_stream_running(false);
        assert!(!c.overlay_open(), "stopping the stream closes the overlay");
    }

    #[test]
    fn connected_pads_are_stored() {
        let mut c = Core::new("pt_BR", 100);
        assert_eq!(c.pads(), 0);
        c.set_pads(2);
        assert_eq!(c.pads(), 2);
    }

    #[test]
    fn slint_codes_map_to_actions() {
        assert_eq!(Action::from_code(4), Some(Action::Accept));
        assert_eq!(Action::from_code(8), Some(Action::Menu));
        assert_eq!(Action::from_code(9), None);
    }
}
