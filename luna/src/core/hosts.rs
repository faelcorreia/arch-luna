//! Hosts and apps on the Home screen: the host cards, the apps grid of the chosen host, and the answers of the
//! owners. Imports only `types`; focus and item counts are `Core` methods from `nav`.

use super::types::{Action, App, AppsError, Focus, Host, Request, Tab};
use super::Core;

/// Apps per row of the grid. Slint draws the grid with the row and column the core gives.
pub const APP_COLUMNS: usize = 4;

/// State of the apps grid for the chosen host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppsState {
    /// No host chosen yet.
    Idle,
    Loading,
    Ready,
    Unreachable,
    /// The list ran past `list_timeout_s` and was killed: the host did not answer (Enter asks again).
    TimedOut,
    Failed,
}

impl Core {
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

    /// Items of the host row on Home: one card per host, then the "Add host by IP" card (the last one).
    pub(super) fn home_row(&self) -> usize {
        self.hosts.len() + 1
    }

    pub fn apps_state(&self) -> AppsState {
        self.apps_state
    }

    /// Applies the hosts read of the owner (a fresh read, not a diff). The first paired and online host is
    /// chosen when no host is chosen yet.
    pub(super) fn apply_hosts(&mut self, hosts: Vec<Host>) -> Vec<Request> {
        let mut requests = Vec::new();
        // The first hosts on Home, with the focus on the tab bar, move the focus to the first host.
        let first = self.tab == Tab::Home && self.hosts.is_empty() && self.focus == Focus::Tabs;
        self.hosts = hosts;
        if first && !self.hosts.is_empty() {
            self.focus = Focus::Item(0);
        }
        let kept = self.selected.as_deref().is_some_and(|a| self.hosts.iter().any(|h| h.address == a));
        if !kept {
            self.selected = None;
            self.apps.clear();
            self.apps_state = AppsState::Idle;
            // First host that is paired and online: its apps show without a key press.
            if let Some(h) = self.hosts.iter().find(|h| h.paired && h.online) {
                requests.extend(self.choose_host(h.address.clone()));
            }
        }
        self.clamp_focus();
        requests
    }

    /// Applies the apps of a host. An answer for a host that is no longer chosen is ignored.
    pub(super) fn apply_apps(&mut self, address: String, result: Result<Vec<App>, AppsError>) -> Vec<Request> {
        if self.selected.as_deref() != Some(address.as_str()) {
            return Vec::new();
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
            Err(AppsError::TimedOut) => {
                self.apps.clear();
                self.apps_state = AppsState::TimedOut;
            }
            Err(AppsError::Failed) => {
                self.apps.clear();
                self.apps_state = AppsState::Failed;
            }
        }
        Vec::new()
    }

    /// Home: the host row (items `0..home_row`: host cards, then the add card), then the apps grid (items
    /// `home_row..`, `APP_COLUMNS` wide).
    pub(super) fn apply_on_home(&mut self, i: usize, action: Action) -> Vec<Request> {
        let row = self.home_row();
        let apps = self.apps.len();
        match action {
            Action::Up => {
                if i < row {
                    self.focus = Focus::Tabs;
                } else {
                    let k = i - row;
                    self.focus = if k >= APP_COLUMNS { Focus::Item(i - APP_COLUMNS) } else { Focus::Item(k.min(row - 1)) };
                }
            }
            Action::Down => {
                if i < row {
                    if apps > 0 {
                        self.focus = Focus::Item(row);
                    }
                } else if i - row + APP_COLUMNS < apps {
                    self.focus = Focus::Item(i + APP_COLUMNS);
                }
            }
            Action::Left => {
                let can = if i < row { i > 0 } else { (i - row) % APP_COLUMNS != 0 };
                if can {
                    self.focus = Focus::Item(i - 1);
                }
            }
            Action::Right => {
                let can = if i < row {
                    i + 1 < row
                } else {
                    (i - row) % APP_COLUMNS != APP_COLUMNS - 1 && i + 1 < row + apps
                };
                if can {
                    self.focus = Focus::Item(i + 1);
                }
            }
            Action::Accept => {
                // Only a paired host gets here (nav sends unpaired hosts to pairing, the add card to the
                // keyboard, apps to the stream).
                if let Some(host) = self.hosts.get(i) {
                    let address = host.address.clone();
                    return self.choose_host(address).into_iter().collect();
                }
            }
            _ => {}
        }
        Vec::new()
    }

    /// Chooses a host: its apps are cleared and requested again. A list already running for this host is not asked
    /// again: the owner answers it, and a second request would queue behind it.
    fn choose_host(&mut self, address: String) -> Option<Request> {
        if self.selected.as_deref() == Some(address.as_str()) && self.apps_state == AppsState::Loading {
            return None;
        }
        self.selected = Some(address.clone());
        self.apps.clear();
        self.apps_state = AppsState::Loading;
        Some(Request::ListApps { address })
    }
}

#[cfg(test)]
mod tests {
    use super::super::types::Event;
    use super::*;

    fn host(name: &str, addr: &str, paired: bool, online: bool) -> Host {
        Host { name: name.into(), address: addr.into(), paired, online }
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
        c.apply(Action::Down); // host 0 -> first app (item 3, after the add card)
        assert_eq!(c.focus(), Focus::Item(3));
        c.apply(Action::Left);
        assert_eq!(c.focus(), Focus::Item(3), "left of the first column stays");
        c.apply(Action::Down); // 3 -> 7 (the second row, first column)
        assert_eq!(c.focus(), Focus::Item(7));
        c.apply(Action::Right);
        assert_eq!(c.focus(), Focus::Item(8));
        c.apply(Action::Up); // back to the first row
        assert_eq!(c.focus(), Focus::Item(4));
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
        assert_eq!(c.focus(), Focus::Item(6));
        c.apply(Action::Down); // 6 + 4 = 10 is past the 6 apps
        assert_eq!(c.focus(), Focus::Item(6));
    }

    #[test]
    fn enter_on_a_host_whose_list_is_running_asks_nothing() {
        let mut c = home_with_apps();
        c.apply(Action::Right); // host 2 (10.0.0.2)
        assert_eq!(c.apply(Action::Accept), vec![Request::ListApps { address: "10.0.0.2".into() }]);
        assert!(c.apply(Action::Accept).is_empty(), "the list of 10.0.0.2 is still running");
        assert_eq!((c.selected(), c.apps_state()), (Some("10.0.0.2"), AppsState::Loading));
    }

    #[test]
    fn a_list_that_timed_out_is_asked_again_by_enter() {
        let mut c = home_with_apps();
        c.apply(Action::Right);
        c.apply(Action::Accept);
        c.apply_event(Event::Apps { address: "10.0.0.2".into(), result: Err(AppsError::TimedOut) });
        assert_eq!(c.apps_state(), AppsState::TimedOut);
        assert_eq!(c.apply(Action::Accept), vec![Request::ListApps { address: "10.0.0.2".into() }]);
        assert_eq!(c.apps_state(), AppsState::Loading);
    }

    #[test]
    fn hosts_that_disappear_clamp_the_focus() {
        let mut c = home_with_apps();
        c.apply(Action::Down);
        c.apply(Action::Right);
        c.apply(Action::Right);
        c.apply(Action::Right);
        assert_eq!(c.focus(), Focus::Item(6));
        c.apply_event(Event::Hosts(vec![]));
        assert_eq!((c.focus(), c.selected()), (Focus::Item(0), None), "only the add card is left");
        assert!(c.apps().is_empty());
    }
}
