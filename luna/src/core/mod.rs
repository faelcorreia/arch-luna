//! Core: UI state, screens and intents. Pure: no I/O, no slint, no Command, no D-Bus.
//! Effect requests leave as `Request`; effect results come back as `Event`. `main.rs` wires the owners.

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
}

/// Where the focus is: on the tab bar, or on item `n` of the current screen.
/// The focus never disappears: a screen without items puts it on the tab bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Tabs,
    Item(usize),
}

/// A Moonlight host: listed in `Moonlight.conf` (paired) or found by mDNS (not paired yet).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Host {
    pub name: String,
    pub address: String,
    pub paired: bool,
    pub online: bool,
}

/// An app listed by `moonlight list`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    #[allow(dead_code)] // the stream (slice 10) launches by id
    pub id: u32,
    pub name: String,
}

/// Why the apps of a host could not be listed. The text is translated in the `.slint` files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppsError {
    /// Exit 255 from `moonlight list`: not paired, or the host did not answer.
    Unreachable,
    Failed,
}

/// State of the apps grid for the chosen host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppsState {
    /// No host chosen yet.
    Idle,
    Loading,
    Ready,
    Unreachable,
    Failed,
}

/// Request to the effect owner. The core never executes; it only asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Preferences changed: `config.rs` writes them (atomic write).
    SavePrefs { lang: String, text_scale: u32 },
    /// Power-off intent. No effect until the owner `effects/power.rs` exists.
    PowerOff,
    /// Re-read the hosts (conf, mDNS, online check). Answer: `Event::Hosts`.
    RefreshHosts,
    /// List the apps of a host. Answer: `Event::Apps` with the same address.
    ListApps { address: String },
}

/// Result of an effect owner, sent back to the core. It is the owner's fresh read, not a diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Hosts(Vec<Host>),
    Apps { address: String, result: Result<Vec<App>, AppsError> },
}

/// Valid languages and scales; `config.rs` already filters what comes from disk.
const LANGS: [&str; 2] = ["pt_BR", "en"];
const SCALES: [u32; 3] = [100, 125, 150];
/// Language not set (no prefs yet): the UI shows English. Toggling from here goes to `LANGS[0]`.
const LANG_UNSET: &str = "";
/// Apps per row of the grid. Slint draws the grid with the row and column the core gives.
pub const APP_COLUMNS: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Core {
    tab: Tab,
    focus: Focus,
    lang: String,
    text_scale: u32,
    // Stream and overlay state: there is no stream yet (slice 10); the overlay only opens while one runs.
    stream_running: bool,
    overlay_open: bool,
    pads: usize,
    hosts: Vec<Host>,
    /// Address of the host whose apps are shown.
    selected: Option<String>,
    apps: Vec<App>,
    apps_state: AppsState,
}

impl Core {
    pub fn new(lang: &str, text_scale: u32) -> Core {
        let lang = if LANGS.contains(&lang) { lang } else { LANG_UNSET };
        let text_scale = if SCALES.contains(&text_scale) { text_scale } else { SCALES[0] };
        Core {
            tab: Tab::Home,
            // No host is known yet, so Home has no item and the focus starts on the tab bar.
            focus: Focus::Tabs,
            lang: lang.to_string(),
            text_scale,
            stream_running: false,
            overlay_open: false,
            pads: 0,
            hosts: Vec::new(),
            selected: None,
            apps: Vec::new(),
            apps_state: AppsState::Idle,
        }
    }

    pub fn tab(&self) -> Tab {
        self.tab
    }

    pub fn focus(&self) -> Focus {
        self.focus
    }

    pub fn lang(&self) -> &str {
        &self.lang
    }

    pub fn text_scale(&self) -> u32 {
        self.text_scale
    }

    pub fn hosts(&self) -> &[Host] {
        &self.hosts
    }

    /// Address of the host whose apps are on screen.
    pub fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    pub fn apps(&self) -> &[App] {
        &self.apps
    }

    pub fn apps_state(&self) -> AppsState {
        self.apps_state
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

    /// Applies the result of an effect owner and returns the requests it generated.
    pub fn apply_event(&mut self, event: Event) -> Vec<Request> {
        let mut requests = Vec::new();
        match event {
            Event::Hosts(hosts) => {
                let had_items = self.item_count() > 0;
                self.hosts = hosts;
                if !had_items && self.focus == Focus::Tabs && self.item_count() > 0 {
                    self.focus = Focus::Item(0);
                }
                let kept = self.selected.as_deref().is_some_and(|a| self.hosts.iter().any(|h| h.address == a));
                if !kept {
                    self.selected = None;
                    self.apps.clear();
                    self.apps_state = AppsState::Idle;
                    // First host that is paired and online: its apps show without a key press.
                    if let Some(h) = self.hosts.iter().find(|h| h.paired && h.online) {
                        requests.push(self.choose_host(h.address.clone()));
                    }
                }
                self.clamp_focus();
            }
            Event::Apps { address, result } => {
                if self.selected.as_deref() != Some(address.as_str()) {
                    return requests; // answer for a host that is no longer chosen
                }
                match result {
                    Ok(apps) => {
                        self.apps = apps;
                        self.apps_state = AppsState::Ready;
                    }
                    Err(AppsError::Unreachable) => {
                        self.apps.clear();
                        self.apps_state = AppsState::Unreachable;
                    }
                    Err(AppsError::Failed) => {
                        self.apps.clear();
                        self.apps_state = AppsState::Failed;
                    }
                }
            }
        }
        requests
    }

    /// Applies an action and returns the effect requests it generated.
    pub fn apply(&mut self, action: Action) -> Vec<Request> {
        match action {
            Action::TabPrev => self.switch_tab(-1),
            Action::TabNext => self.switch_tab(1),
            Action::Back => self.go_to(Tab::Home, false),
            _ => match self.focus {
                Focus::Tabs => self.apply_on_tabs(action),
                Focus::Item(i) => self.apply_on_item(i, action),
            },
        }
    }

    fn apply_on_tabs(&mut self, action: Action) -> Vec<Request> {
        match action {
            Action::Left => self.switch_tab(-1),
            Action::Right => self.switch_tab(1),
            Action::Down => {
                if self.item_count() > 0 {
                    self.focus = Focus::Item(0);
                }
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn apply_on_item(&mut self, i: usize, action: Action) -> Vec<Request> {
        match self.tab {
            Tab::Home => self.apply_on_home(i, action),
            _ => self.apply_on_list(i, action),
        }
    }

    /// Settings and Power: a vertical list. Up from the first item goes to the tab bar.
    fn apply_on_list(&mut self, i: usize, action: Action) -> Vec<Request> {
        match action {
            Action::Up => self.focus = if i == 0 { Focus::Tabs } else { Focus::Item(i - 1) },
            Action::Down => self.focus = Focus::Item((i + 1).min(self.item_count().saturating_sub(1))),
            Action::Left => return self.change_setting(i, -1),
            Action::Right => return self.change_setting(i, 1),
            Action::Accept => return self.activate(i),
            _ => {}
        }
        Vec::new()
    }

    /// Home: host cards in a row (items `0..hosts`), then the apps grid (items `hosts..`, `APP_COLUMNS` wide).
    fn apply_on_home(&mut self, i: usize, action: Action) -> Vec<Request> {
        let hosts = self.hosts.len();
        let apps = self.apps.len();
        match action {
            Action::Up => {
                if i < hosts {
                    self.focus = Focus::Tabs;
                } else {
                    let k = i - hosts;
                    self.focus = if k >= APP_COLUMNS {
                        Focus::Item(i - APP_COLUMNS)
                    } else if hosts > 0 {
                        Focus::Item(k.min(hosts - 1))
                    } else {
                        Focus::Tabs
                    };
                }
            }
            Action::Down => {
                if i < hosts {
                    if apps > 0 {
                        self.focus = Focus::Item(hosts);
                    }
                } else if i - hosts + APP_COLUMNS < apps {
                    self.focus = Focus::Item(i + APP_COLUMNS);
                }
            }
            Action::Left => {
                let can = if i < hosts { i > 0 } else { (i - hosts) % APP_COLUMNS != 0 };
                if can {
                    self.focus = Focus::Item(i - 1);
                }
            }
            Action::Right => {
                let can = if i < hosts {
                    i + 1 < hosts
                } else {
                    (i - hosts) % APP_COLUMNS != APP_COLUMNS - 1 && i + 1 < hosts + apps
                };
                if can {
                    self.focus = Focus::Item(i + 1);
                }
            }
            Action::Accept => {
                // Apps launch with the stream (slice 10); for now only a host can be chosen.
                if i < hosts {
                    let address = self.hosts[i].address.clone();
                    return vec![self.choose_host(address)];
                }
            }
            _ => {}
        }
        Vec::new()
    }

    /// Chooses a host: its apps are cleared and requested again.
    fn choose_host(&mut self, address: String) -> Request {
        self.selected = Some(address.clone());
        self.apps.clear();
        self.apps_state = AppsState::Loading;
        Request::ListApps { address }
    }

    fn item_count(&self) -> usize {
        match self.tab {
            Tab::Home => self.hosts.len() + self.apps.len(),
            Tab::Settings => 2,
            Tab::Power => 1,
        }
    }

    /// Keeps the focus on an item that exists; without items it goes to the tab bar.
    fn clamp_focus(&mut self) {
        let n = self.item_count();
        self.focus = match self.focus {
            Focus::Item(i) if n > 0 => Focus::Item(i.min(n - 1)),
            _ => Focus::Tabs,
        };
    }

    /// Changes tab by one step. The focus stays on the tab bar if it was there.
    fn switch_tab(&mut self, step: i32) -> Vec<Request> {
        let n = Tab::ALL.len() as i32;
        let tab = Tab::ALL[(self.tab.index() + step).rem_euclid(n) as usize];
        let keep_tabs = self.focus == Focus::Tabs;
        self.go_to(tab, keep_tabs)
    }

    fn go_to(&mut self, tab: Tab, keep_tabs: bool) -> Vec<Request> {
        self.tab = tab;
        self.focus = if keep_tabs || self.item_count() == 0 { Focus::Tabs } else { Focus::Item(0) };
        if tab == Tab::Home {
            vec![Request::RefreshHosts]
        } else {
            Vec::new()
        }
    }

    /// Left/right change the value of the focused item in Settings (language and scale).
    fn change_setting(&mut self, i: usize, step: i32) -> Vec<Request> {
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
            _ => return Vec::new(),
        }
        self.save_request()
    }

    fn activate(&mut self, i: usize) -> Vec<Request> {
        match (self.tab, i) {
            (Tab::Settings, 0) => {
                self.toggle_lang();
                self.save_request()
            }
            (Tab::Settings, 1) => self.change_setting(1, 1),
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

    fn host(name: &str, addr: &str, paired: bool, online: bool) -> Host {
        Host { name: name.into(), address: addr.into(), paired, online }
    }

    /// Settings with the focus on its first item.
    fn on_settings() -> Core {
        let mut c = Core::new("pt_BR", 100);
        c.apply(Action::TabNext);
        c.apply(Action::Down);
        c
    }

    fn apps(n: u32) -> Vec<App> {
        (1..=n).map(|id| App { id, name: format!("app {id}") }).collect()
    }

    /// Home with two hosts and six apps of the first one (already loaded).
    fn home_with_apps() -> Core {
        let mut c = Core::new("pt_BR", 100);
        c.apply_event(Event::Hosts(vec![host("a", "10.0.0.1", true, true), host("b", "10.0.0.2", true, true)]));
        c.apply_event(Event::Apps { address: "10.0.0.1".into(), result: Ok(apps(6)) });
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
    fn empty_home_puts_focus_on_the_tab_bar() {
        let mut c = Core::new("pt_BR", 100);
        assert_eq!(c.focus(), Focus::Tabs);
        c.apply(Action::Down);
        assert_eq!(c.focus(), Focus::Tabs, "Home without hosts has no focusable item");
        c.apply(Action::Right);
        assert_eq!(c.tab(), Tab::Settings, "the tab bar still switches tabs");
        assert_eq!(c.focus(), Focus::Tabs, "left/right on the tab bar keeps the focus there");
        c.apply(Action::Down);
        assert_eq!(c.focus(), Focus::Item(0), "down goes into the items of Settings");
    }

    #[test]
    fn tabs_cycle_and_reset_focus() {
        let mut c = Core::new("pt_BR", 100);
        c.apply(Action::TabNext);
        assert_eq!(c.tab(), Tab::Settings);
        c.apply(Action::Down);
        c.apply(Action::Down);
        assert_eq!(c.focus(), Focus::Item(1));
        c.apply(Action::TabPrev);
        assert_eq!((c.tab(), c.focus()), (Tab::Home, Focus::Tabs));
        c.apply(Action::TabPrev);
        assert_eq!((c.tab(), c.focus()), (Tab::Power, Focus::Tabs));
        c.apply(Action::Down);
        assert_eq!(c.focus(), Focus::Item(0));
    }

    #[test]
    fn focus_stays_inside_the_tab_and_up_leaves_to_the_tab_bar() {
        let mut c = Core::new("pt_BR", 100);
        c.apply(Action::TabNext);
        for _ in 0..5 {
            c.apply(Action::Down);
        }
        assert_eq!(c.focus(), Focus::Item(1));
        c.apply(Action::Up);
        assert_eq!(c.focus(), Focus::Item(0));
        c.apply(Action::Up);
        assert_eq!(c.focus(), Focus::Tabs);
    }

    #[test]
    fn accept_on_language_switches_and_requests_save() {
        let mut c = on_settings();
        let reqs = c.apply(Action::Accept);
        assert_eq!(c.lang(), "en");
        assert_eq!(reqs, vec![Request::SavePrefs { lang: "en".into(), text_scale: 100 }]);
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

    #[test]
    fn power_off_only_emits_intent() {
        let mut c = Core::new("pt_BR", 100);
        c.apply(Action::TabNext);
        c.apply(Action::TabNext);
        c.apply(Action::Down);
        assert!(c.apply(Action::Accept) == vec![Request::PowerOff]);
    }

    #[test]
    fn back_goes_to_home() {
        let mut c = on_settings();
        c.apply(Action::Back);
        assert_eq!((c.tab(), c.focus()), (Tab::Home, Focus::Tabs));
    }

    #[test]
    fn entering_home_asks_for_the_hosts() {
        let mut c = Core::new("pt_BR", 100);
        c.apply(Action::TabNext);
        assert_eq!(c.apply(Action::TabPrev), vec![Request::RefreshHosts]);
    }

    #[test]
    fn first_paired_online_host_is_chosen_and_its_apps_asked() {
        let mut c = Core::new("pt_BR", 100);
        let reqs = c.apply_event(Event::Hosts(vec![
            host("off", "10.0.0.9", true, false),
            host("new", "10.0.0.8", false, true),
            host("pc", "10.0.0.1", true, true),
        ]));
        assert_eq!(reqs, vec![Request::ListApps { address: "10.0.0.1".into() }]);
        assert_eq!((c.selected(), c.apps_state()), (Some("10.0.0.1"), AppsState::Loading));
        assert_eq!(c.focus(), Focus::Item(0));
    }

    #[test]
    fn apps_answer_only_for_the_chosen_host() {
        let mut c = home_with_apps();
        assert_eq!((c.apps().len(), c.apps_state()), (6, AppsState::Ready));
        c.apply_event(Event::Apps { address: "10.0.0.2".into(), result: Ok(apps(1)) });
        assert_eq!(c.apps().len(), 6, "the answer of another host is ignored");
        c.apply_event(Event::Apps { address: "10.0.0.1".into(), result: Err(AppsError::Unreachable) });
        assert_eq!((c.apps().len(), c.apps_state()), (0, AppsState::Unreachable));
    }

    #[test]
    fn accept_on_a_host_chooses_it() {
        let mut c = home_with_apps();
        c.apply(Action::Accept);
        assert_eq!(c.selected(), Some("10.0.0.1"));
        let reqs = c.apply(Action::Right);
        assert!(reqs.is_empty());
        assert_eq!(c.focus(), Focus::Item(1));
        assert_eq!(c.apply(Action::Accept), vec![Request::ListApps { address: "10.0.0.2".into() }]);
        assert_eq!(c.apps_state(), AppsState::Loading);
        assert!(c.apps().is_empty(), "the old apps are not shown for the new host");
    }

    #[test]
    fn grid_moves_by_row_and_stays_inside_the_row() {
        let mut c = home_with_apps();
        c.apply(Action::Down); // host 0 -> first app (item 2)
        assert_eq!(c.focus(), Focus::Item(2));
        c.apply(Action::Left);
        assert_eq!(c.focus(), Focus::Item(2), "left of the first column stays");
        c.apply(Action::Down); // 2 -> 6 (the second row, first column)
        assert_eq!(c.focus(), Focus::Item(6));
        c.apply(Action::Right);
        assert_eq!(c.focus(), Focus::Item(7));
        c.apply(Action::Up); // back to the first row
        assert_eq!(c.focus(), Focus::Item(3));
        c.apply(Action::Up); // first row, column 1: the host in that position (host 1)
        assert_eq!(c.focus(), Focus::Item(1));
        c.apply(Action::Up);
        assert_eq!(c.focus(), Focus::Tabs);
    }

    #[test]
    fn grid_does_not_go_past_the_last_app() {
        let mut c = home_with_apps();
        c.apply(Action::Down);
        c.apply(Action::Right);
        c.apply(Action::Right);
        c.apply(Action::Right); // column 3 is the last one of the row
        assert_eq!(c.focus(), Focus::Item(5));
        c.apply(Action::Down); // 5 + 4 = 9 is past the 6 apps
        assert_eq!(c.focus(), Focus::Item(5));
    }

    #[test]
    fn hosts_that_disappear_clamp_the_focus() {
        let mut c = home_with_apps();
        c.apply(Action::Down);
        c.apply(Action::Right);
        c.apply(Action::Right);
        c.apply(Action::Right);
        assert_eq!(c.focus(), Focus::Item(5));
        c.apply_event(Event::Hosts(vec![]));
        assert_eq!((c.focus(), c.selected()), (Focus::Tabs, None));
        assert!(c.apps().is_empty());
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
