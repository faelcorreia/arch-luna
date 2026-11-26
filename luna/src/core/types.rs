//! Shared types of the core: intents, tabs, focus, the data the owners send, and the requests back to them.
//! This file imports nothing from the core; every domain file may import it.

/// Input intent (see the input layer table in ARCH.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Up,
    Down,
    Left,
    Right,
    Accept,
    Back,
    TabPrev,
    TabNext,
    Menu,
    /// X on the gamepad: a space on the virtual keyboard, nothing elsewhere.
    Space,
    /// Y on the gamepad: upper case on the virtual keyboard, nothing elsewhere.
    Shift,
}

impl Action {
    /// Code sent by Slint (fixed order, same as the comment in `ui/app.slint`).
    pub fn from_code(code: i32) -> Option<Action> {
        Some(match code {
            0 => Action::Up,
            1 => Action::Down,
            2 => Action::Left,
            3 => Action::Right,
            4 => Action::Accept,
            5 => Action::Back,
            6 => Action::TabPrev,
            7 => Action::TabNext,
            8 => Action::Menu,
            _ => return None,
        })
    }
}

/// Screen tabs. The order is Slint's (`tab-index`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Home,
    Settings,
    Power,
}

impl Tab {
    pub const ALL: [Tab; 3] = [Tab::Home, Tab::Settings, Tab::Power];

    pub fn index(self) -> i32 {
        Tab::ALL.iter().position(|t| *t == self).unwrap_or(0) as i32
    }
}

/// Where the focus is: on the tab bar, or on item `n` of the current screen.
/// The focus never disappears: a screen without items puts it on the tab bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Tabs,
    Item(usize),
}

/// A Moonlight host: listed in `Moonlight.conf` (paired) or found by mDNS (not paired yet).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Host {
    pub name: String,
    pub address: String,
    pub paired: bool,
    pub online: bool,
}

/// An app listed by `moonlight list`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    #[allow(dead_code)] // listed by id; the stream launches by name (`moonlight stream <host> "<app>"`)
    pub id: u32,
    pub name: String,
}

/// Why the apps of a host could not be listed. The text is translated in the `.slint` files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppsError {
    /// Exit 255 from `moonlight list`: not paired, or the host did not answer.
    Unreachable,
    Failed,
}

/// Network connectivity as NetworkManager reports it. Any link to a network counts as online (`online`): Moonlight
/// streams over the LAN, and a network without internet (`Limited`) still reaches the PC.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Connectivity {
    #[default]
    Unknown,
    Offline,
    Portal,
    Limited,
    Full,
}

impl Connectivity {
    pub fn online(self) -> bool {
        matches!(self, Connectivity::Portal | Connectivity::Limited | Connectivity::Full)
    }
}

/// A Wi-Fi network in range: open or WPA-PSK/SAE (enterprise and WEP are not offered).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    pub ssid: String,
    /// Signal strength, 0 to 100.
    pub strength: u8,
    pub secured: bool,
    /// A profile for it already exists (connecting asks no password; X forgets it).
    pub saved: bool,
}

/// What the network owner read: a fresh read, not a diff. `connected` is the SSID of the Wi-Fi link in use.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetSnapshot {
    pub connectivity: Connectivity,
    /// There is a Wi-Fi adapter (NetworkManager has a wireless device).
    pub wifi: bool,
    pub networks: Vec<Network>,
    pub connected: Option<String>,
}

/// A secret (the Wi-Fi password). Its `Debug` prints `Secret(***)`, so a request logged with `{:?}` never shows it.
/// It is read only with `expose`, at the last step before the D-Bus dictionary.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Secret {
        Secret(value.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Secret(***)")
    }
}

/// Request to the effect owner. The core never executes; it only asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Preferences changed: `config.rs` writes them (atomic write).
    SavePrefs { lang: String, text_scale: u32 },
    /// Power-off intent. No effect until the owner `adapters/power.rs` exists.
    PowerOff,
    /// Re-read the hosts (conf, mDNS, online check). Answer: `Event::Hosts`.
    RefreshHosts,
    /// List the apps of a host. Answer: `Event::Apps` with the same address.
    ListApps { address: String },
    /// Pair a host. The owner makes the PIN (`Event::PairPin`), runs `moonlight pair`, re-reads `srvcert`
    /// (`Event::PairResult`), and then re-reads the hosts (`Event::Hosts`).
    Pair { address: String },
    /// The user confirmed the cancel of the pairing in progress. The owner kills its `moonlight pair` child
    /// (only that one) and sends no result: no `PairResult`, no `ConfigDirty`.
    CancelPair,
    /// Stream an app. Answer: `Event::StreamEnded` when the process exits.
    Stream { address: String, app: String },
    /// Re-read the network (NetworkManager signals also send this). Answer: `Event::Network`.
    RefreshNetwork,
    /// Ask for a Wi-Fi scan, then re-read. Answer: `Event::Network`.
    WifiScan,
    /// Connect to a Wi-Fi network. `password` None is an open network, or a saved profile (no password asked).
    /// The password goes only into the D-Bus dictionary of the owner, never in argv, env, files or logs.
    /// Answer: `Event::WifiResult`, then `Event::ConfigDirty` on success, then `Event::Network`.
    WifiConnect { ssid: String, password: Option<Secret>, hidden: bool },
    /// Remove the saved profiles of a network. Answer: `Event::Network`.
    WifiForget { ssid: String },
}

/// What an intent on the Wi-Fi screen asks for: requests to the owner, or a keyboard to open (`nav` opens it,
/// because the keyboard is another domain).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WifiAction {
    Requests(Vec<Request>),
    TypeName,
    TypePassword,
}

/// Result of an effect owner, sent back to the core. It is the owner's fresh read, not a diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Hosts(Vec<Host>),
    Apps { address: String, result: Result<Vec<App>, AppsError> },
    /// The PIN the owner made for a pairing; the user types it on the PC.
    PairPin { address: String, pin: String },
    /// `srvcert` of the host after `moonlight pair` exited: `paired` is true only when it is there.
    PairResult { address: String, paired: bool },
    /// `moonlight pair` ran past `pair_timeout_s` and was killed: the PC did not answer.
    PairTimedOut { address: String },
    /// The paired hosts changed on disk: the vault saves (no consumer until slice 15).
    ConfigDirty,
    /// `moonlight stream` exited. `started` is false when the process could not be started at all.
    StreamEnded { started: bool },
    /// The network owner's read (connectivity, Wi-Fi list, the network in use).
    Network(NetSnapshot),
    /// The Wi-Fi connect ended: `connected` is true only when the link is up.
    WifiResult { ssid: String, connected: bool },
    /// No connection `network_timeout_s` after boot: the Wi-Fi screen may open (the core checks its last read).
    BootNetworkTimeout,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slint_codes_map_to_actions() {
        assert_eq!(Action::from_code(4), Some(Action::Accept));
        assert_eq!(Action::from_code(8), Some(Action::Menu));
        assert_eq!(Action::from_code(9), None);
    }
}
