//! Tabs and focus: the tab bar, the moves along a list screen, the focus kept on an item that exists, and the
//! change of tab. The coordinator `nav` calls these; they are part of its dispatch (see `nav.rs`).

use crate::core::types::{Action, Focus, Request, Tab};
use crate::core::Core;

impl Core {
    pub fn tab(&self) -> Tab {
        self.tab
    }

    pub fn focus(&self) -> Focus {
        self.focus
    }

    pub(super) fn apply_on_tabs(&mut self, action: Action) -> Vec<Request> {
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

    /// Settings and Power: a vertical list. Up from the first item goes to the tab bar.
    pub(super) fn apply_on_list(&mut self, i: usize, action: Action) -> Vec<Request> {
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

    /// Number of focusable items on the current screen.
    pub(in crate::core) fn item_count(&self) -> usize {
        match self.tab {
            Tab::Home => self.home_row() + self.apps.len(),
            Tab::Settings => 11,
            Tab::Power => 1,
        }
    }

    /// Keeps the focus on an item that exists; without items it goes to the tab bar.
    pub(in crate::core) fn clamp_focus(&mut self) {
        let n = self.item_count();
        self.focus = match self.focus {
            Focus::Item(i) if n > 0 => Focus::Item(i.min(n - 1)),
            _ => Focus::Tabs,
        };
    }

    /// Changes tab by one step. The focus stays on the tab bar if it was there.
    pub(super) fn switch_tab(&mut self, step: i32) -> Vec<Request> {
        let n = Tab::ALL.len() as i32;
        let tab = Tab::ALL[(self.tab.index() + step).rem_euclid(n) as usize];
        let keep_tabs = self.focus == Focus::Tabs;
        self.go_to(tab, keep_tabs)
    }

    pub(super) fn go_to(&mut self, tab: Tab, keep_tabs: bool) -> Vec<Request> {
        self.tab = tab;
        self.focus = if keep_tabs || self.item_count() == 0 { Focus::Tabs } else { Focus::Item(0) };
        if tab == Tab::Home {
            vec![Request::RefreshHosts]
        } else {
            Vec::new()
        }
    }
}
