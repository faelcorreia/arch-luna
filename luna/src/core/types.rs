//! Shared types of the core: intents, tabs, focus, the data the owners send, and the requests back to them.
//! This file imports nothing from the core; every domain file may import it.

mod audio;
mod bluetooth;
mod display;

pub use audio::{AudioSnapshot, HdmiProfile, Sink, SinkKind};
pub use bluetooth::{BtDevice, BtOp, BtSnapshot, DeviceKind, PromptKind};
pub use display::{DisplayMode, DisplaySnapshot, Output as DisplayOutput};

use std::net::Ipv4Addr;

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
    /// The connection in use, for the Network screen (`None` when there is no link).
    pub link: Option<ActiveLink>,
}

/// Wired or Wi-Fi: the Network screen shows the Wi-Fi fields (SSID, signal, frequency) only for Wi-Fi.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LinkKind {
    #[default]
    Wired,
    Wifi,
}

/// The connection in use as the Network screen shows it. IPv4 and DNS are the ones in use (from DHCP or fixed).
/// `manual` and `manual_dns` say how the profile is set: a fixed address, or fixed DNS with DHCP for the rest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActiveLink {
    pub kind: LinkKind,
    /// SSID for Wi-Fi, the connection name for wired.
    pub name: String,
    /// Wi-Fi: 0 to 100. Wired: none.
    pub signal: Option<u8>,
    pub frequency_mhz: Option<u32>,
    /// Link speed in Mb/s (wired speed, or the Wi-Fi bit rate).
    pub speed_mbps: Option<u32>,
    pub mac: String,
    pub address: Option<(Ipv4Addr, u8)>,
    pub gateway: Option<Ipv4Addr>,
    pub dns: Vec<Ipv4Addr>,
    pub ipv6: Option<String>,
    pub manual: bool,
    pub manual_dns: bool,
}

/// How the IPv4 of the connection in use is set. `Manual` and `ManualDns` are checked by `core/netconf/form.rs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IpConfig {
    /// Automatic (DHCP) for address, gateway and DNS: the profile goes back to `auto`.
    Auto,
    /// A fixed address, prefix, gateway and up to two DNS servers.
    Manual { address: Ipv4Addr, prefix: u8, gateway: Ipv4Addr, dns: Vec<Ipv4Addr> },
    /// DHCP keeps the address and the gateway; only the DNS servers are fixed (an empty list is DHCP's DNS).
    ManualDns { dns: Vec<Ipv4Addr> },
}

/// The fields of the Manual IP form (and the DNS of the Manual DNS form).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetField {
    Address,
    Prefix,
    Gateway,
    Dns1,
    Dns2,
}

/// The lines of the connection test, in the order the screen shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    Gateway,
    Dns,
    Internet,
    Host,
}

/// Why a line of the test failed. The text is translated in the `.slint` files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// No answer in time (for the gateway: neither port 80 nor 53 answered).
    Timeout,
    /// The network refused the connection or has no route.
    Unreachable,
    /// The host answered with "connection refused" (it is there, but nothing listens on the port).
    Refused,
    NotResolved,
    /// NetworkManager: no link at all.
    Offline,
    /// NetworkManager: a link, but no internet.
    NoInternet,
    /// NetworkManager: a captive portal is in the way.
    Portal,
}

/// The result of one line of the test. `Skipped` is a line with no target (no gateway, no PC known).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Ok { ms: Option<u32> },
    Failed(Reason),
    Skipped,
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
    /// Preferences changed: `config.rs` writes them (atomic write). `audio_sink` is the chosen output ("" none);
    /// `display_mode` is auto, mirror, extend or only, with `display_output` for only.
    SavePrefs { lang: String, text_scale: u32, auto_pad: bool, audio_sink: String, display_mode: String, display_output: String },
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
    /// Set the IPv4 of the connection in use and reactivate it. Answer: `Event::NetApplied`, then `Event::ConfigDirty`
    /// on success, then `Event::Network`.
    NetApply(IpConfig),
    /// Probe the gateway, DNS and the PC (TCP connect only, no ICMP). Answer: `Event::NetProbes`.
    NetProbe { gateway: Option<Ipv4Addr>, host: Option<String> },
    /// Re-read the Bluetooth adapter and devices. Answer: `Event::Bluetooth`.
    BtRefresh,
    /// Start (true) or stop (false) a search. The owner stops it by itself after 30 s. Answer: `Event::Bluetooth`.
    BtScan(bool),
    /// Connect a known device. Answer: `Event::BtOpResult`, then `Event::Bluetooth`.
    BtConnect { address: String },
    /// Disconnect a device. Answer: `Event::BtOpResult`, then `Event::Bluetooth`.
    BtDisconnect { address: String },
    /// Pair, trust and connect a device. The owner shows the passkey or the confirmation (`Event::BtPrompt`).
    /// Answer: `Event::BtOpResult`, then `Event::ConfigDirty` on success, then `Event::Bluetooth`.
    BtPair { address: String },
    /// Forget a device (remove its pairing). Answer: `Event::BtOpResult`, then `Event::Bluetooth`.
    BtForget { address: String },
    /// The answer to a confirmation prompt (A yes, B no). The owner replies to the device.
    BtReply { accept: bool },
    /// B during a pairing that shows a passkey: the owner cancels it on the device. Answer: `Event::BtOpResult`.
    BtCancelPair { address: String },
    /// Keep (true) or stop (false) the search of the auto-pairing of controllers (item 14). It stays on until asked
    /// off; the owner reads the devices on each tick. Answer: `Event::Bluetooth`.
    BtAutoScan(bool),
    /// Pair a controller the auto search found. The owner's agent accepts its Just Works or confirmation only (a typed
    /// code still goes to the screen). Answer: `Event::BtOpResult`, then `Event::ConfigDirty` on success, then `Event::Bluetooth`.
    BtAutoPair { address: String },
    /// A device of the audio kind connected: it should become the audio output. PLACEHOLDER: nothing handles it
    /// yet; `adapters/audio.rs` (item 15) takes it.
    PreferAudioSink { address: String },
    /// Re-read the audio (sinks, default, volume, HDMI profiles). Answer: `Event::Audio`.
    AudioRefresh,
    /// Make a sink the output and remember it as the preference; the owner unmutes it and plays the test sound.
    /// Answer: `Event::AudioResult`, then `Event::ConfigDirty` on success, then `Event::Audio`.
    AudioSetSink { name: String },
    /// Turn on an HDMI profile of a card. Answer: `Event::AudioResult`, then `Event::Audio`.
    AudioSetProfile { card: String, profile: String },
    /// Volume of the default output, in percent (0 to 150). Answer: `Event::AudioResult`, then `Event::Audio`.
    AudioSetVolume(u32),
    /// Mute (true) or unmute the default output. Answer: `Event::AudioResult`, then `Event::Audio`.
    AudioSetMute(bool),
    /// Play the short test sound on the default output. Answer: `Event::AudioResult`.
    AudioTestSound,
    /// Re-read the outputs (`xrandr --query`). Answer: `Event::Display`.
    DisplayRefresh,
    /// Apply a screen mode with `moon-display`. Answer: `Event::DisplayResult`, then `Event::ConfigDirty` on success,
    /// then `Event::Display`.
    DisplayApply(DisplayMode),
}

/// What an intent on the Wi-Fi screen asks for: requests to the owner, or a keyboard to open (`nav` opens it,
/// because the keyboard is another domain).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WifiAction {
    Requests(Vec<Request>),
    TypeName,
    TypePassword,
}

/// What an intent on the Network screen asks for: requests to the owner, or a keyboard to open with the field's
/// current text (`nav` opens it, because the keyboard is another domain).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetconfAction {
    Requests(Vec<Request>),
    Type { field: NetField, text: String },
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
    /// The IPv4 change ended: `ok` is true only when the connection is active again with it.
    NetApplied { ok: bool },
    /// The probes of the connection test (the Internet line is the NetworkManager check, not a probe).
    NetProbes { gateway: Outcome, dns: Outcome, host: Outcome },
    /// The Bluetooth read (adapter, devices), sent after each request and on each search tick.
    Bluetooth(BtSnapshot),
    /// The result of an operation on a device (`ok` false: it failed; the device list is read again after it).
    BtOpResult { address: String, op: BtOp, ok: bool },
    /// A code for the passkey screen (see `PromptKind`). A confirmation or a typed code waits for `Request::BtReply`
    /// (the owner's agent is waiting). Its name is the device's, from the last read.
    BtPrompt { address: String, code: String, kind: PromptKind },
    /// A device connected or disconnected (a read's transition); the core keeps the last one for the toasts.
    BtConnection { address: String, name: String, kind: DeviceKind, connected: bool },
    /// The audio read (outputs, default, volume, HDMI profiles).
    Audio(AudioSnapshot),
    /// The result of a user request on the audio (`ok` false: it failed, or the test sound did not play).
    AudioResult { ok: bool },
    /// The outputs read.
    Display(DisplaySnapshot),
    /// The result of a screen mode change.
    DisplayResult { ok: bool },
    #[cfg_attr(not(test), allow(dead_code))] // settings saved: emitted by the vault (item 17)
    SettingsSaved,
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
