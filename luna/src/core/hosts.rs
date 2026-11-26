//! Hosts and apps on the Home screen: the host cards, the apps grid of the chosen host, and the answers of the
//! owners. Imports only `types`; focus and item counts are `Core` methods from `nav`.

use super::types::{Action, App, AppsError, Event, Focus, Host, Request};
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

    pub fn apps_state(&self) -> AppsState {
        self.apps_state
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

    /// Home: host cards in a row (items `0..hosts`), then the apps grid (items `hosts..`, `APP_COLUMNS` wide).
    pub(super) fn apply_on_home(&mut self, i: usize, action: Action) -> Vec<Request> {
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
}

#[cfg(test)]
mod tests {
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
}
