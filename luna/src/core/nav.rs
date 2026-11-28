//! Navigation: tabs, focus, and the dispatch of an intent to the screen that has the focus.
//! It is the coordinator of the core: the domain files (`hosts`, `settings`, `power`, `pairing`, `stream`)
//! import only `types` and call back into `nav` through `Core` methods. Results of the owners are routed here.

use super::address;
use super::keyboard::{Done, Mode, Purpose};
use super::netconf::field_max_len;
use super::network::{Opened, PSK_MAX, SSID_MAX};
use super::overlay::MenuItem;
use super::types::{Action, Event, Focus, NetconfAction, Request, Tab, WifiAction};
use super::{ConfirmKind, Core};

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
        // Enter is Submit only for the virtual keyboard; with it closed it is the Accept it always was.
        let action = match action {
            Action::Submit if !self.keyboard_open() => Action::Accept,
            other => other,
        };
        let mut requests = self.apply_route(action);
        requests.extend(self.autopad_sync());
        requests
    }

    fn apply_route(&mut self, action: Action) -> Vec<Request> {
        // While Luna is hidden (a stream runs and the overlay is down) no popup takes the controls: a prompt that came
        // up unseen (a pairing a nearby device started) must not get the player's A.
        if self.luna_hidden() {
            return Vec::new();
        }
        // The yes-or-no popup is opened only with no keyboard up, and it answers first.
        if let Some(requests) = self.confirm_answer(action) {
            return requests;
        }
        if self.pairing_open() {
            return self.apply_pairing(action);
        }
        if self.keyboard_open() {
            return self.apply_keyboard_action(action);
        }
        // The first screen (password or language) is the first thing the boot shows; nothing else takes the controls.
        if self.boot_active() {
            return self.apply_boot(action);
        }
        if self.save_open() {
            return self.apply_save(action);
        }
        if self.bt_prompt_open() {
            return self.apply_bt_prompt(action);
        }
        // The overlay takes the controls while it is up (the stream keeps them otherwise).
        if self.overlay_open() {
            return self.apply_overlay(action);
        }
        if self.playing.is_some() {
            return Vec::new();
        }
        if self.bt_open() {
            return self.apply_bt_screen(action);
        }
        if self.audio_open() {
            return self.apply_audio_screen(action);
        }
        if self.display_open() {
            return self.apply_display_screen(action);
        }
        if self.system_open() {
            return self.apply_system_screen(action);
        }
        if self.wifi_open() {
            return self.apply_wifi_screen(action);
        }
        if self.netconf_open() {
            return self.apply_netconf_screen(action);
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
        let bt_connection = matches!(event, Event::BtConnection { .. });
        self.toast_observe(&event);
        let mut requests = self.apply_route_event(event);
        if bt_connection {
            self.toast_bt_transition();
        }
        requests.extend(self.autopad_sync());
        requests
    }

    fn apply_route_event(&mut self, event: Event) -> Vec<Request> {
        match event {
            Event::Hosts(hosts) => self.apply_hosts(hosts),
            Event::Apps { address, result } => self.apply_apps(address, result),
            Event::PairPin { .. }
            | Event::PairResult { .. }
            | Event::PairTimedOut { .. } => self.apply_pair_event(event),
            Event::ConfigDirty => {
                self.config_changed();
                self.apply_pair_event(event)
            }
            Event::StreamEnded { started } => {
                self.close_overlay();
                self.apply_stream_ended(started)
            }
            Event::Network(_) | Event::WifiResult { .. } | Event::BootNetworkTimeout => self.apply_network(event),
            Event::NetApplied { .. } | Event::NetProbes { .. } => self.apply_netconf_event(event),
            Event::Bluetooth(_) | Event::BtOpResult { .. } | Event::BtPrompt { .. } | Event::BtConnection { .. } => {
                self.apply_bt_event(event)
            }
            Event::Audio(_) | Event::AudioResult { .. } => self.apply_audio_event(event),
            Event::Display(_) | Event::DisplayResult { .. } => self.apply_display_event(event),
            Event::System(_) | Event::Diagnostics(_) => self.apply_system_event(event),
            Event::Vault(_)
            | Event::VaultPlace(_)
            | Event::VaultOpened(_)
            | Event::VaultChecked(_)
            | Event::VaultFailed(_)
            | Event::SettingsSaved => self.apply_vault_event(event),
            // A toast says it (`toast_observe`); the power tab and the popup read the vault's state.
            Event::PowerFailed => Vec::new(),
            Event::Prefs(prefs) => {
                self.apply_prefs(prefs);
                Vec::new()
            }
        }
    }

    /// The overlay takes the controls: its menu, or the Audio, Display or Bluetooth screen opened from it (B there
    /// returns to the menu). B on the menu is Back to game.
    fn apply_overlay(&mut self, action: Action) -> Vec<Request> {
        if self.bt_open() {
            return self.apply_bt_screen(action);
        }
        if self.audio_open() {
            return self.apply_audio_screen(action);
        }
        if self.display_open() {
            return self.apply_display_screen(action);
        }
        match action {
            Action::Up => self.overlay_focus = self.overlay_focus.saturating_sub(1),
            Action::Down => self.overlay_focus = (self.overlay_focus + 1).min(MenuItem::ALL.len() - 1),
            Action::Back => self.close_overlay(),
            Action::Accept => return self.overlay_accept(),
            _ => {}
        }
        Vec::new()
    }

    /// Accept on the menu's item: Back to game closes it; the screens open; End stream and Quit game ask the owner
    /// (the overlay stays up until the stream has ended); Power off is the Power tab's intent.
    fn overlay_accept(&mut self) -> Vec<Request> {
        match MenuItem::ALL[self.overlay_focus] {
            MenuItem::Back => self.close_overlay(),
            MenuItem::Audio => return self.open_audio(),
            MenuItem::Display => return self.open_display(),
            MenuItem::Bluetooth => return self.open_bluetooth(),
            MenuItem::EndStream => return vec![Request::EndStream],
            MenuItem::QuitGame => {
                if let Some(address) = self.selected.clone() {
                    return vec![Request::QuitGame { address }];
                }
            }
            MenuItem::PowerOff => self.open_confirm(ConfirmKind::PowerOff),
        }
        Vec::new()
    }

    /// The overlay menu is what the window shows (not one of the screens opened from it).
    pub fn overlay_menu_open(&self) -> bool {
        self.overlay_open() && !self.audio_open() && !self.display_open() && !self.bt_open()
    }

    /// Closes the overlay and the screens opened from it (Back to game, or the stream ended).
    pub(super) fn close_overlay(&mut self) {
        self.overlay_open = false;
        self.overlay_focus = 0;
        self.close_audio();
        self.close_display();
        self.close_bluetooth_screens();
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

    /// The Network screen takes the controls. A field asks for the keyboard, with its text in it.
    fn apply_netconf_screen(&mut self, action: Action) -> Vec<Request> {
        match self.netconf_action(action) {
            NetconfAction::Requests(requests) => requests,
            NetconfAction::Type { field, text } => {
                self.open_keyboard_with(Purpose::NetField(field), Mode::Ip, field_max_len(field), &text);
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
                self.save_typing_cancelled();
                Vec::new()
            }
            Some(Done::Confirm(text)) => match purpose {
                // The vault's keyboards decide for themselves whether they close (an empty or unequal one stays or returns).
                Purpose::VaultOpen => self.boot_typed(text),
                Purpose::VaultNew | Purpose::VaultRepeat | Purpose::VaultCurrent => self.save_typed(purpose, text),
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
                // A network field keeps the text (the form checks it when applied).
                Purpose::NetField(field) => {
                    self.close_keyboard();
                    self.netconf_field_done(field, &text);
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
            Tab::Settings if i == 3 => self.open_netconf(),
            Tab::Settings if i == 4 => self.open_bluetooth(),
            Tab::Settings if i == 6 => self.open_audio(),
            Tab::Settings if i == 7 => self.open_display(),
            Tab::Settings if i == 8 => self.open_system(),
            Tab::Settings if i == 9 => self.open_save(),
            Tab::Settings => self.activate_setting(i),
            Tab::Power => self.activate_power(i),
            Tab::Home => Vec::new(),
        }
    }

    /// Number of focusable items on the current screen.
    pub(super) fn item_count(&self) -> usize {
        match self.tab {
            Tab::Home => self.home_row() + self.apps.len(),
            Tab::Settings => 10,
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
mod tests;
