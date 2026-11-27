//! System in the core: Settings row 8, the facts of the machine (read by `adapters/diag.rs`) and "Save diagnostics"
//! (the report goes to the boot stick). The resolution and the IP are read by the display and network owners; the
//! core only reads its own state. Pure: the owner does the I/O. The screen is `ui/screens/system.slint`. Tests in
//! `core/system/tests.rs`.

use super::types::{Action, DiagError, Event, Focus, Request, SystemInfo};
use super::Core;

/// The Settings row of this screen.
pub(super) const SETTINGS_ROW: usize = 8;
/// Up and Down scroll the facts one line at a time; the screen clamps the scroll at the end of the list.
const MAX_SCROLL: usize = 64;

/// The last "Save diagnostics": nothing yet, running, saved on the boot stick, or failed (why).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum DiagState {
    #[default]
    Idle,
    Running,
    Saved,
    Failed(DiagError),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SystemState {
    info: SystemInfo,
    open: bool,
    scroll: usize,
    diag: DiagState,
}

impl SystemState {
    pub fn info(&self) -> &SystemInfo {
        &self.info
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn scroll(&self) -> usize {
        self.scroll
    }

    pub fn diag(&self) -> &DiagState {
        &self.diag
    }
}

impl Core {
    pub fn system(&self) -> &SystemState {
        &self.system
    }

    /// The resolution of the first screen that is on, from the display owner's last read.
    pub fn system_resolution(&self) -> Option<String> {
        self.display().snapshot().connected().find_map(|o| o.mode.clone())
    }

    /// The IPv4 address of the connection in use, without the prefix, from the network owner's last read.
    pub fn system_ip(&self) -> Option<String> {
        self.net().snapshot().link.as_ref().and_then(|l| l.address).map(|(a, _)| a.to_string())
    }

    pub(super) fn system_open(&self) -> bool {
        self.system.open
    }

    /// Settings row 8: opens the screen and asks for a fresh read of the facts.
    pub(super) fn open_system(&mut self) -> Vec<Request> {
        self.system.open = true;
        self.system.scroll = 0;
        let mut requests = vec![Request::SystemRefresh];
        requests.extend(self.vault_refresh_request());
        requests
    }

    /// Back returns to Settings; Up and Down scroll; Enter saves the diagnostics (the only row to act on).
    pub(super) fn apply_system_screen(&mut self, action: Action) -> Vec<Request> {
        match action {
            Action::Back => {
                self.system.open = false;
                self.focus = Focus::Item(SETTINGS_ROW);
                Vec::new()
            }
            Action::Up => {
                self.system.scroll = self.system.scroll.saturating_sub(1);
                Vec::new()
            }
            Action::Down => {
                self.system.scroll = (self.system.scroll + 1).min(MAX_SCROLL);
                Vec::new()
            }
            Action::Accept => self.generate_diagnostics(),
            _ => Vec::new(),
        }
    }

    /// One report at a time: a second Enter while the report is being saved does nothing.
    fn generate_diagnostics(&mut self) -> Vec<Request> {
        if self.system.diag == DiagState::Running {
            return Vec::new();
        }
        self.system.diag = DiagState::Running;
        vec![Request::GenerateDiagnostics]
    }

    pub(super) fn apply_system_event(&mut self, event: Event) -> Vec<Request> {
        match event {
            Event::System(info) => {
                self.system.info = info;
                self.system.info.vault = self.vault.state();
            }
            Event::Diagnostics(Ok(())) => self.system.diag = DiagState::Saved,
            Event::Diagnostics(Err(e)) => self.system.diag = DiagState::Failed(e),
            _ => {}
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests;
