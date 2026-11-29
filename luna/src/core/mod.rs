//! Core: UI state, screens and intents. Pure: no I/O, no slint, no Command, no D-Bus.
//! Effect requests leave as `Request`; effect results come back as `Event`. `main.rs` wires the owners.
//!
//! One file per domain: `nav` (tabs, focus, dispatch), `hosts` (Home), `settings`, `power`, `overlay`,
//! `pairing` (PIN screen), `stream` (play, return). `types` holds what crosses the boundary.
//! This file only composes: the state and its constructor.

mod address;
mod audio;
mod confirm;
mod bluetooth;
mod display;
mod hosts;
mod keyboard;
mod nav;
mod netconf;
mod network;
mod overlay;
mod pairing;
mod power;
mod settings;
mod stream;
mod support;
mod system;
mod toast;
mod types;
mod vault;

pub use audio::Row as AudioRow;
pub use confirm::Kind as ConfirmKind;
pub use bluetooth::{DeviceAction, Row as BtRow, View as BtView};
pub use display::Row as DisplayRow;
pub use system::DiagState;
pub use hosts::{AppsState, APP_COLUMNS};
pub use keyboard::{Key, Keyboard, KeyKind, Mode, Purpose};
pub use netconf::{FormError, FormKind, NetconfState, View as NetconfView};
pub use network::{Opened, Status as WifiStatus};
pub use pairing::PairState;
pub use toast::{Kind as ToastKind, Toast};
pub use vault::boot::Gate;
pub use vault::save::{Need, Phase, SaveError};
pub use types::{
    ActiveLink, Action, App, AppsError, AudioSnapshot, BootMode, BtDevice, BtOp, BtSnapshot, Check, Connectivity, Decode, DeviceKind,
    DiagError, DisplayMode, DisplayOutput, DisplaySnapshot, Event, Focus, Gpu, Host, HdmiProfile, IpConfig, LinkKind, LANGS, NetField,
    NetSnapshot, Network, Outcome, Prefs, PromptKind, Reason, Request, Secret, Sink, SinkKind, Support, SystemInfo, VaultError, VaultState, VaultWhy,
};

use types::Tab;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Core {
    tab: Tab,
    focus: Focus,
    lang: String,
    text_scale: u32,
    /// Name of the app being streamed. `Some` while the stream runs (the window is hidden by the bridge).
    playing: Option<String>,
    /// The last stream could not start (moonlight missing or not executable).
    stream_failed: bool,
    overlay_open: bool,
    /// The focus in the overlay menu (an index into `overlay::MenuItem::ALL`).
    overlay_focus: usize,
    pads: usize,
    /// Setting "Reconnect known controllers" (Settings row 5, on by default; `bluetooth/autopair.rs`).
    auto_pad: bool,
    /// Settings > Bitrate in Mbps (0 Auto; `settings.rs`, `adapters/moonlight/bitrate.rs`).
    bitrate: u32,
    /// The time since Luna started, set by the bridge (the clock of the vault's autosave).
    clock: std::time::Duration,
    hosts: Vec<Host>,
    /// Address of the host whose apps are shown.
    selected: Option<String>,
    apps: Vec<App>,
    apps_state: AppsState,
    pairing: PairState,
    config_dirty: bool,
    /// The virtual keyboard, while it is open (it takes the controls, like the pairing screen).
    keyboard: Option<keyboard::Keyboard>,
    /// Wi-Fi: the last read of the network owner, the Wi-Fi screen and its connect attempt.
    net: network::NetState,
    /// The Network screen (Settings row 3): details, Configure IP and the connection test.
    netconf: netconf::NetconfState,
    /// Settings > Bluetooth: the list, the device screen and the passkey prompt.
    bt: bluetooth::BtState,
    /// Settings > Audio: outputs, volume, mute and the test sound (`audio.rs`).
    audio: audio::AudioState,
    /// Settings > Display: the mode and the outputs (`display.rs`).
    display: display::DisplayState,
    /// Toasts: the queue on screen and the baselines of the network and the output (`toast.rs`).
    /// Settings > System: the facts of the machine, the screen and the diagnostics (`system.rs`).
    system: system::SystemState,
    /// The vault on the boot pendrive: its state, the first screen, Save settings (`vault.rs`).
    vault: vault::VaultView,
    /// The yes-or-no popup (Delete saved settings, Power off): `confirm.rs`.
    confirm: confirm::State,
    /// Toasts: the queue on screen and the baselines of the network and the output (`toast.rs`).
    toasts: toast::State,
    /// The stream hint over Moonlight's window: its length and when it leaves (`stream.rs`).
    hint: stream::Hint,
}

impl Core {
    pub fn new(lang: &str, text_scale: u32) -> Core {
        let (lang, text_scale) = settings::initial(lang, text_scale);
        Core {
            tab: Tab::Home,
            // No host is known yet, so Home has no item and the focus starts on the tab bar.
            focus: Focus::Tabs,
            lang,
            text_scale,
            playing: None,
            stream_failed: false,
            overlay_open: false,
            overlay_focus: 0,
            pads: 0,
            auto_pad: true,
            bitrate: 0,
            clock: std::time::Duration::ZERO,
            hosts: Vec::new(),
            selected: None,
            apps: Vec::new(),
            apps_state: AppsState::Idle,
            pairing: PairState::Idle,
            config_dirty: false,
            keyboard: None,
            net: network::NetState::default(),
            netconf: netconf::NetconfState::default(),
            bt: bluetooth::BtState::default(),
            audio: audio::AudioState::default(),
            display: display::DisplayState::default(),
            system: system::SystemState::default(),
            vault: vault::VaultView::default(),
            confirm: confirm::State::default(),
            toasts: toast::State::default(),
            hint: stream::Hint::default(),
        }
    }
}
