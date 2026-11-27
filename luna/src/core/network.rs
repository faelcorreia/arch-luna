//! Network in the core: the last read of the owner, the Wi-Fi screen (opened at boot or from Settings), its list,
//! and the connect, forget and hidden-network intents. Pure: the owner `adapters/network.rs` does the I/O. The
//! screen's text is in `ui/screens/wifi.slint`; this file keeps the state and the numbers it reads.
//! Tests in `core/network/tests.rs`.

use super::types::{Action, Event, Focus, NetSnapshot, Network, Request, Secret, WifiAction};
use super::Core;

/// Longest network name (bytes, IEEE 802.11) and WPA passphrase limits (bytes).
pub const SSID_MAX: usize = 32;
pub const PSK_MIN: usize = 8;
pub const PSK_MAX: usize = 63;

/// The last connect attempt, as the screen shows it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Idle,
    Connecting,
    Connected,
    Failed,
}

/// Where the Wi-Fi screen was opened from: the boot check (Back skips to Home) or Settings (Back goes back there).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opened {
    Boot,
    Settings,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetState {
    snapshot: NetSnapshot,
    screen: Option<Opened>,
    /// Item of the Wi-Fi screen: the networks, then "Hidden network", then "Scan again".
    focus: usize,
    status: Status,
    /// SSID of the last connect attempt.
    attempt: Option<String>,
    /// The boot screen was shown or skipped already: it does not open again.
    boot_done: bool,
    /// Hidden network whose name is typed, waiting for its password (`None` when nothing is typed).
    hidden_name: Option<String>,
}

impl NetState {
    pub fn snapshot(&self) -> &NetSnapshot {
        &self.snapshot
    }

    pub fn screen(&self) -> Option<Opened> {
        self.screen
    }

    pub fn focus(&self) -> usize {
        self.focus
    }

    pub fn status(&self) -> Status {
        self.status
    }

    pub fn attempt(&self) -> Option<&str> {
        self.attempt.as_deref()
    }

    /// The network whose password is typed (the SSID of the password keyboard), if any.
    pub fn password_target(&self) -> Option<&str> {
        self.attempt.as_deref()
    }

    pub fn networks(&self) -> &[Network] {
        &self.snapshot.networks
    }

    /// Items of the Wi-Fi screen: the networks, "Hidden network" and "Scan again".
    pub fn item_count(&self) -> usize {
        self.snapshot.networks.len() + 2
    }

    pub(super) fn online(&self) -> bool {
        self.snapshot.connectivity.online()
    }
}

impl Core {
    pub fn net(&self) -> &NetState {
        &self.net
    }

    pub(super) fn wifi_open(&self) -> bool {
        self.net.screen.is_some()
    }

    /// Opens the Wi-Fi screen and asks for a scan (from Settings, or the boot check).
    pub(super) fn open_wifi(&mut self, from: Opened) -> Vec<Request> {
        self.net.screen = Some(from);
        self.net.focus = 0;
        self.net.status = Status::Idle;
        self.net.attempt = None;
        vec![Request::WifiScan]
    }

    /// Closes the Wi-Fi screen. Back from the boot check skips it for good; from Settings the focus goes back
    /// to the Wi-Fi row.
    fn close_wifi(&mut self) {
        match self.net.screen.take() {
            Some(Opened::Boot) => self.net.boot_done = true,
            Some(Opened::Settings) => self.focus = Focus::Item(2),
            None => {}
        }
        self.clamp_focus();
    }

    /// Intent on the Wi-Fi screen (the keyboard, when open, takes the controls before this).
    pub(super) fn wifi_action(&mut self, action: Action) -> WifiAction {
        let count = self.net.item_count();
        match action {
            Action::Up => self.net.focus = self.net.focus.saturating_sub(1),
            Action::Down => self.net.focus = (self.net.focus + 1).min(count - 1),
            Action::Back => self.close_wifi(),
            Action::Accept => return self.wifi_accept(self.net.focus),
            // X: forget the network in focus, if a profile is saved for it.
            Action::Space => {
                let saved = self.net.networks().get(self.net.focus).filter(|n| n.saved);
                if let Some(net) = saved {
                    return WifiAction::Requests(vec![Request::WifiForget { ssid: net.ssid.clone() }]);
                }
            }
            _ => {}
        }
        WifiAction::Requests(Vec::new())
    }

    fn wifi_accept(&mut self, i: usize) -> WifiAction {
        if self.net.status == Status::Connecting {
            return WifiAction::Requests(Vec::new());
        }
        let n = self.net.networks().len();
        if i == n {
            return WifiAction::TypeName;
        }
        if i > n {
            return WifiAction::Requests(vec![Request::WifiScan]);
        }
        let net = self.net.networks()[i].clone();
        if self.net.snapshot.connected.as_deref() == Some(net.ssid.as_str()) {
            return WifiAction::Requests(Vec::new());
        }
        // A secured network with no saved profile needs its password; a saved one connects with its profile.
        if net.secured && !net.saved {
            self.net.hidden_name = None;
            self.net.attempt = Some(net.ssid);
            return WifiAction::TypePassword;
        }
        WifiAction::Requests(vec![self.connect_request(net.ssid, None, false)])
    }

    /// A hidden name was typed: it is kept for its password. False when the name is not usable.
    pub(super) fn wifi_name_done(&mut self, text: &str) -> bool {
        if text.is_empty() || text.len() > SSID_MAX {
            return false;
        }
        self.net.hidden_name = Some(text.to_string());
        self.net.attempt = Some(text.to_string());
        true
    }

    /// The password was typed for the network in progress. None when it is not usable (the keyboard stays open).
    /// An empty password is an open network, for a hidden name only.
    pub(super) fn wifi_password_done(&mut self, text: &str) -> Option<Vec<Request>> {
        let hidden = self.net.hidden_name.clone();
        let ssid = hidden.clone().or_else(|| self.net.attempt.clone())?;
        let password = if hidden.is_some() && text.is_empty() {
            None
        } else if (PSK_MIN..=PSK_MAX).contains(&text.len()) {
            Some(Secret::new(text))
        } else {
            return None;
        };
        self.net.hidden_name = None;
        Some(vec![self.connect_request(ssid, password, hidden.is_some())])
    }

    /// The keyboard was cancelled: a hidden name in progress is dropped.
    pub(super) fn wifi_typing_cancelled(&mut self) {
        self.net.hidden_name = None;
    }

    fn connect_request(&mut self, ssid: String, password: Option<Secret>, hidden: bool) -> Request {
        self.net.status = Status::Connecting;
        self.net.attempt = Some(ssid.clone());
        Request::WifiConnect { ssid, password, hidden }
    }

    /// Results of the owner: its read, the end of a connect, and the boot check.
    pub(super) fn apply_network(&mut self, event: Event) -> Vec<Request> {
        match event {
            Event::Network(snapshot) => {
                self.net.snapshot = snapshot;
                // A link that comes up while the boot screen is open takes the user to Home.
                if self.net.screen == Some(Opened::Boot) && self.net.online() {
                    self.close_wifi();
                }
                let n = self.net.item_count();
                self.net.focus = self.net.focus.min(n - 1);
            }
            Event::WifiResult { ssid, connected } => {
                if self.net.attempt.as_deref() == Some(ssid.as_str()) {
                    self.net.status = if connected { Status::Connected } else { Status::Failed };
                    if connected && self.net.screen == Some(Opened::Boot) {
                        self.close_wifi();
                    }
                }
            }
            Event::BootNetworkTimeout => {
                // The first screen (password, language) comes first: the Wi-Fi screen waits until it is over.
                if self.boot_active() {
                    self.boot_wifi_later();
                    return Vec::new();
                }
                if !self.net.boot_done && self.net.screen.is_none() && !self.net.online() {
                    return self.open_wifi(Opened::Boot);
                }
            }
            _ => {}
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests;
