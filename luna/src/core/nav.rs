//! Navigation: tabs, focus, and the dispatch of an intent to the screen that has the focus.
//! It is the coordinator of the core: the domain files (`hosts`, `settings`, `power`, `pairing`, `stream`)
//! import only `types` and call back into `nav` through `Core` methods. Results of the owners are routed here.

use super::address;
use super::keyboard::{Done, Mode, Purpose};
use super::network::{Opened, PSK_MAX, SSID_MAX};
use super::types::{Action, Event, Focus, Request, Tab, WifiAction};
use super::Core;

impl Core {
    pub fn tab(&self) -> Tab {
        self.tab
    }

    pub fn focus(&self) -> Focus {
        self.focus
    }

    /// Applies an action and returns the effect requests it generated.
    /// While the pairing screen is open it takes the controls, and so does the virtual keyboard; while a stream
    /// runs the controls belong to Moonlight.
    pub fn apply(&mut self, action: Action) -> Vec<Request> {
        if self.pairing_open() {
            return self.apply_pairing(action);
        }
        if self.keyboard_open() {
            return self.apply_keyboard_action(action);
        }
        if self.playing.is_some() {
            return Vec::new();
        }
        if self.wifi_open() {
            return self.apply_wifi_screen(action);
        }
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

    /// Routes the result of an owner to its domain.
    pub fn apply_event(&mut self, event: Event) -> Vec<Request> {
        match event {
            Event::Hosts(hosts) => self.apply_hosts(hosts),
            Event::Apps { address, result } => self.apply_apps(address, result),
            Event::PairPin { .. }
            | Event::PairResult { .. }
            | Event::PairTimedOut { .. }
            | Event::ConfigDirty => self.apply_pair_event(event),
            Event::StreamEnded { started } => self.apply_stream_ended(started),
            Event::Network(_) | Event::WifiResult { .. } | Event::BootNetworkTimeout => self.apply_network(event),
        }
    }

    /// The Wi-Fi screen takes the controls. Its intents that need the keyboard open it here.
    fn apply_wifi_screen(&mut self, action: Action) -> Vec<Request> {
        match self.wifi_action(action) {
            WifiAction::Requests(requests) => requests,
            WifiAction::TypeName => {
                self.open_keyboard(Purpose::WifiHidden, Mode::Text, SSID_MAX);
                Vec::new()
            }
            WifiAction::TypePassword => {
                self.open_keyboard(Purpose::WifiPassword, Mode::Password, PSK_MAX);
                Vec::new()
            }
        }
    }

    /// The keyboard takes the controls. Its close is routed here: a confirmed "Add host by IP" with a valid address
    /// goes on to the pairing; any other confirm keeps the keyboard open, marked invalid.
    fn apply_keyboard_action(&mut self, action: Action) -> Vec<Request> {
        let Some(purpose) = self.keyboard().map(|kb| kb.purpose()) else { return Vec::new() };
        match self.apply_keyboard(action) {
            None => Vec::new(),
            Some(Done::Cancel) => {
                self.close_keyboard();
                self.wifi_typing_cancelled();
                Vec::new()
            }
            Some(Done::Confirm(text)) => match purpose {
                Purpose::AddHost => {
                    let address = text.trim().to_string();
                    if address::is_valid(&address) {
                        self.close_keyboard();
                        self.start_pairing(address)
                    } else {
                        self.mark_keyboard_invalid();
                        Vec::new()
                    }
                }
                // A hidden name goes on to its password (the keyboard is reopened for it).
                Purpose::WifiHidden => {
                    if self.wifi_name_done(&text) {
                        self.open_keyboard(Purpose::WifiPassword, Mode::Password, PSK_MAX);
                    } else {
                        self.mark_keyboard_invalid();
                    }
                    Vec::new()
                }
                Purpose::WifiPassword => match self.wifi_password_done(&text) {
                    Some(requests) => {
                        self.close_keyboard();
                        requests
                    }
                    None => {
                        self.mark_keyboard_invalid();
                        Vec::new()
                    }
                },
            },
        }
    }

    /// Opens the virtual keyboard for "Add host by IP" (Accept on the add card).
    fn open_add_host(&mut self) {
        self.open_keyboard(Purpose::AddHost, Mode::Ip, address::MAX_LEN);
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
        if self.tab == Tab::Home && action == Action::Accept {
            return self.accept_on_home(i);
        }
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

    /// Accept on a Home item. An unpaired host starts the pairing; a paired host or an app goes on to the
    /// hosts (choose) or the stream (play). Accepting anything clears the "could not start" message.
    fn accept_on_home(&mut self, i: usize) -> Vec<Request> {
        self.stream_failed = false;
        let hosts = self.hosts.len();
        if i == hosts {
            // The "Add host by IP" card, the last item of the host row.
            self.open_add_host();
            return Vec::new();
        }
        if i < hosts {
            if !self.hosts[i].paired {
                let address = self.hosts[i].address.clone();
                return self.start_pairing(address);
            }
            return self.apply_on_home(i, Action::Accept);
        }
        let app = i - (hosts + 1);
        match self.apps.get(app).map(|a| a.name.clone()) {
            Some(app) => self.start_stream(app),
            None => Vec::new(),
        }
    }

    /// Accept on item `i` of the current list screen.
    fn activate(&mut self, i: usize) -> Vec<Request> {
        match self.tab {
            // The Wi-Fi row opens the Wi-Fi screen; the other rows are in `settings.rs`.
            Tab::Settings if i == 2 => self.open_wifi(Opened::Settings),
            Tab::Settings => self.activate_setting(i),
            Tab::Power => self.activate_power(i),
            Tab::Home => Vec::new(),
        }
    }

    /// Number of focusable items on the current screen.
    pub(super) fn item_count(&self) -> usize {
        match self.tab {
            Tab::Home => self.home_row() + self.apps.len(),
            Tab::Settings => 3,
            Tab::Power => 1,
        }
    }

    /// Keeps the focus on an item that exists; without items it goes to the tab bar.
    pub(super) fn clamp_focus(&mut self) {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Host, KeyKind, PairState};

    /// Settings with the focus on its first item.
    fn on_settings() -> Core {
        let mut c = Core::new("pt_BR", 100);
        c.apply(Action::TabNext);
        c.apply(Action::Down);
        c
    }

    /// Empty Home with the focus on the add card (its only item).
    fn on_add_card() -> Core {
        let mut c = Core::new("pt_BR", 100);
        c.apply(Action::Down);
        assert_eq!(c.focus(), Focus::Item(0));
        c
    }

    #[test]
    fn empty_home_has_the_add_card_as_its_only_item() {
        let mut c = Core::new("pt_BR", 100);
        assert_eq!(c.focus(), Focus::Tabs);
        c.apply(Action::Down);
        assert_eq!(c.focus(), Focus::Item(0), "the add card is focusable on an empty Home");
        c.apply(Action::Right);
        assert_eq!(c.focus(), Focus::Item(0), "nothing to the right of the add card");
        c.apply(Action::Up);
        assert_eq!(c.focus(), Focus::Tabs);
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
        assert_eq!((c.tab(), c.focus()), (Tab::Home, Focus::Item(0)));
        c.apply(Action::TabPrev);
        assert_eq!((c.tab(), c.focus()), (Tab::Power, Focus::Item(0)));
        c.apply(Action::TabNext);
        assert_eq!(c.tab(), Tab::Home);
        c.apply(Action::Up);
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
        assert_eq!(c.focus(), Focus::Item(2), "Settings has three items");
        c.apply(Action::Up);
        assert_eq!(c.focus(), Focus::Item(1));
        c.apply(Action::Up);
        assert_eq!(c.focus(), Focus::Item(0));
        c.apply(Action::Up);
        assert_eq!(c.focus(), Focus::Tabs);
    }

    #[test]
    fn back_goes_to_home() {
        let mut c = on_settings();
        c.apply(Action::Back);
        assert_eq!((c.tab(), c.focus()), (Tab::Home, Focus::Item(0)));
    }

    #[test]
    fn entering_home_asks_for_the_hosts() {
        let mut c = Core::new("pt_BR", 100);
        c.apply(Action::TabNext);
        assert_eq!(c.apply(Action::TabPrev), vec![Request::RefreshHosts]);
    }

    #[test]
    fn accept_on_the_add_card_opens_the_keyboard_for_an_ip() {
        let mut c = on_add_card();
        assert!(c.apply(Action::Accept).is_empty());
        let kb = c.keyboard().expect("keyboard open");
        assert_eq!((kb.purpose(), kb.mode()), (Purpose::AddHost, Mode::Ip));
        assert_eq!(c.apply(Action::Right), Vec::new(), "the keyboard takes the d-pad, not Home");
        assert_eq!(c.focus(), Focus::Item(0), "Home keeps its focus behind the keyboard");
    }

    #[test]
    fn a_valid_address_goes_on_to_pairing() {
        let mut c = on_add_card();
        c.apply(Action::Accept);
        c.type_text("192.168.0.10");
        let requests = c.apply(Action::Menu);
        assert_eq!(requests, vec![Request::Pair { address: "192.168.0.10".into() }]);
        assert!(c.keyboard().is_none(), "the keyboard closes");
        assert!(matches!(c.pairing(), PairState::Waiting { address, .. } if address == "192.168.0.10"));
    }

    #[test]
    fn an_invalid_address_keeps_the_keyboard_open_and_marked() {
        let mut c = on_add_card();
        c.apply(Action::Accept);
        c.type_text("192.168.0.300");
        assert!(c.apply(Action::Menu).is_empty());
        let kb = c.keyboard().expect("still open");
        assert!(kb.invalid());
        assert_eq!(kb.text(), "192.168.0.300");
        assert!(c.pairing() == &PairState::Idle);
        c.type_text("1");
        assert!(!c.keyboard().unwrap().invalid(), "the next edit clears the mark");
    }

    #[test]
    fn cancel_closes_the_keyboard_without_pairing() {
        let mut c = on_add_card();
        c.apply(Action::Accept);
        c.type_text("pc");
        let cancel = c.keyboard().unwrap().keys().iter().position(|k| k.kind == KeyKind::Cancel).unwrap();
        for _ in 0..50 {
            let kb = c.keyboard().unwrap();
            let (cur, target) = (kb.keys()[kb.focus()], kb.keys()[cancel]);
            if kb.focus() == cancel {
                break;
            }
            c.apply(if cur.row != target.row {
                if target.row > cur.row { Action::Down } else { Action::Up }
            } else if target.col > cur.col {
                Action::Right
            } else {
                Action::Left
            });
        }
        assert_eq!(c.keyboard().unwrap().focus(), cancel, "the cancel key is reachable");
        assert!(c.apply(Action::Accept).is_empty());
        assert!(c.keyboard().is_none());
        assert_eq!(c.pairing(), &PairState::Idle);
    }

    #[test]
    fn hosts_arriving_first_take_the_focus_from_the_tab_bar() {
        let mut c = Core::new("pt_BR", 100);
        let host = Host { name: "PC".into(), address: "192.0.2.1".into(), paired: false, online: true };
        c.apply_event(Event::Hosts(vec![host]));
        assert_eq!(c.focus(), Focus::Item(0));
    }
}
