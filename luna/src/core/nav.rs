//! Navigation: tabs, focus, and the dispatch of an intent to the screen that has the focus.
//! It is the coordinator of the core: the domain files (`hosts`, `settings`, `power`, `pairing`, `stream`)
//! import only `types` and call back into `nav` through `Core` methods. Results of the owners are routed here.

use super::types::{Action, Event, Focus, Request, Tab};
use super::Core;

impl Core {
    pub fn tab(&self) -> Tab {
        self.tab
    }

    pub fn focus(&self) -> Focus {
        self.focus
    }

    /// Applies an action and returns the effect requests it generated.
    /// While the pairing screen is open it takes the controls; while a stream runs they belong to Moonlight.
    pub fn apply(&mut self, action: Action) -> Vec<Request> {
        if self.pairing_open() {
            return self.apply_pairing(action);
        }
        if self.playing.is_some() {
            return Vec::new();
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
        if i < hosts {
            if !self.hosts[i].paired {
                let address = self.hosts[i].address.clone();
                return self.start_pairing(address);
            }
            return self.apply_on_home(i, Action::Accept);
        }
        match self.apps.get(i - hosts).map(|a| a.name.clone()) {
            Some(app) => self.start_stream(app),
            None => Vec::new(),
        }
    }

    /// Accept on item `i` of the current list screen.
    fn activate(&mut self, i: usize) -> Vec<Request> {
        match self.tab {
            Tab::Settings => self.activate_setting(i),
            Tab::Power => self.activate_power(i),
            Tab::Home => Vec::new(),
        }
    }

    /// Number of focusable items on the current screen.
    pub(super) fn item_count(&self) -> usize {
        match self.tab {
            Tab::Home => self.hosts.len() + self.apps.len(),
            Tab::Settings => 2,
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

    /// Settings with the focus on its first item.
    fn on_settings() -> Core {
        let mut c = Core::new("pt_BR", 100);
        c.apply(Action::TabNext);
        c.apply(Action::Down);
        c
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
}
