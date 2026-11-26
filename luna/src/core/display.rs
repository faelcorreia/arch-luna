//! Display in the core: the Display screen (Settings row 7): mirror, extend, one output only, and detect again.
//! The mode is a preference, applied at start by `adapters/display.rs` (through `moon-display`). Pure: the owner does
//! the I/O. The screen is `ui/screens/display.slint`. Tests in `core/display/tests.rs`.

use super::types::{Action, DisplayMode, DisplaySnapshot, Event, Focus, Request};
use super::Core;

/// The Settings row of this screen.
pub(super) const SETTINGS_ROW: usize = 7;

/// One row of the Display screen. Mirror and extend need two screens; "only" lists the connected outputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Mirror,
    Extend,
    /// Index into the snapshot's outputs.
    Only(usize),
    /// Runs `moon-display auto` again (the mode goes back to auto).
    Detect,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DisplayState {
    snapshot: DisplaySnapshot,
    open: bool,
    focus: usize,
    mode: DisplayMode,
    failed: bool,
}

impl DisplayState {
    pub fn snapshot(&self) -> &DisplaySnapshot {
        &self.snapshot
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn focus(&self) -> usize {
        self.focus
    }

    pub fn mode(&self) -> &DisplayMode {
        &self.mode
    }

    pub fn failed(&self) -> bool {
        self.failed
    }

    pub fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        if self.snapshot.connected().count() >= 2 {
            rows.extend([Row::Mirror, Row::Extend]);
        }
        for (i, _) in self.snapshot.outputs.iter().enumerate().filter(|(_, o)| o.connected) {
            rows.push(Row::Only(i));
        }
        rows.push(Row::Detect);
        rows
    }

    /// Whether the row is the mode in use.
    pub fn is_current(&self, row: &Row) -> bool {
        match (row, &self.mode) {
            (Row::Mirror, DisplayMode::Mirror) | (Row::Extend, DisplayMode::Extend) | (Row::Detect, DisplayMode::Auto) => true,
            (Row::Only(i), DisplayMode::Only(name)) => self.snapshot.outputs.get(*i).is_some_and(|o| &o.name == name),
            _ => false,
        }
    }
}

impl Core {
    pub fn display(&self) -> &DisplayState {
        &self.display
    }

    pub(super) fn display_open(&self) -> bool {
        self.display.open
    }

    /// Closes the Display screen without moving the focus (the overlay does it when it closes or the stream ends).
    pub(super) fn close_display(&mut self) {
        self.display.open = false;
    }

    /// The preference of the mode, read at start (`config.rs`).
    pub(super) fn set_display_mode(&mut self, mode: DisplayMode) {
        self.display.mode = mode;
    }

    /// Settings row 7: opens the Display screen and asks for a fresh read.
    pub(super) fn open_display(&mut self) -> Vec<Request> {
        self.display.open = true;
        self.display.focus = 0;
        self.display.failed = false;
        vec![Request::DisplayRefresh]
    }

    pub(super) fn apply_display_screen(&mut self, action: Action) -> Vec<Request> {
        let rows = self.display.rows();
        match action {
            Action::Back => {
                self.display.open = false;
                self.focus = Focus::Item(SETTINGS_ROW);
                Vec::new()
            }
            Action::Up => {
                self.display.focus = self.display.focus.saturating_sub(1);
                Vec::new()
            }
            Action::Down => {
                self.display.focus = (self.display.focus + 1).min(rows.len().saturating_sub(1));
                Vec::new()
            }
            Action::Accept => match rows.get(self.display.focus).cloned() {
                Some(row) => self.apply_display_row(&row),
                None => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    fn apply_display_row(&mut self, row: &Row) -> Vec<Request> {
        let mode = match row {
            Row::Mirror => DisplayMode::Mirror,
            Row::Extend => DisplayMode::Extend,
            Row::Detect => DisplayMode::Auto,
            Row::Only(i) => match self.display.snapshot.outputs.get(*i) {
                Some(o) => DisplayMode::Only(o.name.clone()),
                None => return Vec::new(),
            },
        };
        self.display.mode = mode.clone();
        let mut requests = self.save_request();
        requests.push(Request::DisplayApply(mode));
        requests
    }

    pub(super) fn apply_display_event(&mut self, event: Event) -> Vec<Request> {
        match event {
            Event::Display(snapshot) => {
                self.display.snapshot = snapshot;
                let n = self.display.rows().len();
                self.display.focus = self.display.focus.min(n.saturating_sub(1));
            }
            Event::DisplayResult { ok } => self.display.failed = !ok,
            _ => {}
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests;
