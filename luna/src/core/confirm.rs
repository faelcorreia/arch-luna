//! A yes-or-no popup over the screen (item 18): "Delete saved settings?" (the first screen) and "Power off?" (the Power
//! tab and the overlay menu). The focus starts on Cancel. A (Accept) on Confirm says yes; B (Back) says no. The answer
//! goes back to `nav.rs`, which asks the owner. Left and Right (Up and Down) move the focus. Tests in `core/confirm/tests.rs`.

use super::types::{Action, Request};
use super::Core;

/// What the popup asks about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    DeleteVault,
    PowerOff,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct State {
    kind: Option<Kind>,
    /// The focus is on the confirm button (false: Cancel, the default).
    yes: bool,
}

impl Core {
    /// The popup on screen, if any.
    pub fn confirm(&self) -> Option<Kind> {
        self.confirm.kind
    }

    /// Whether the confirm button has the focus.
    pub fn confirm_yes_focused(&self) -> bool {
        self.confirm.yes
    }

    pub(super) fn confirm_open(&self) -> bool {
        self.confirm.kind.is_some()
    }

    pub(super) fn open_confirm(&mut self, kind: Kind) {
        self.confirm = State { kind: Some(kind), yes: false };
    }

    /// The popup takes the controls while it is up. Its answer, when confirmed, is what the owner is asked to do.
    pub(super) fn confirm_answer(&mut self, action: Action) -> Option<Vec<Request>> {
        if !self.confirm_open() {
            return None;
        }
        Some(match self.apply_confirm(action) {
            Some(Kind::DeleteVault) => self.boot_delete_request(),
            Some(Kind::PowerOff) if self.vault().power_failed() => self.power_off_unsaved(),
            Some(Kind::PowerOff) => self.power_off_now(),
            None => Vec::new(),
        })
    }

    /// Routes an intent to the popup. Returns the kind when it was confirmed; the popup closes either way.
    pub(super) fn apply_confirm(&mut self, action: Action) -> Option<Kind> {
        match action {
            Action::Left | Action::Up => self.confirm.yes = false,
            Action::Right | Action::Down => self.confirm.yes = true,
            Action::Back => self.confirm = State::default(),
            Action::Accept => {
                let answer = self.confirm;
                self.confirm = State::default();
                return if answer.yes { answer.kind } else { None };
            }
            _ => {}
        }
        None
    }
}

#[cfg(test)]
mod tests;
