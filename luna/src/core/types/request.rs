//! Requests the core sends to the effect owners (the core never executes them; `main.rs` routes each one to its owner).
//! Split from `types.rs` to keep that file under the size brake.

use super::{DisplayMode, IpConfig, Secret};
use std::net::Ipv4Addr;

/// Request to the effect owner. The core never executes; it only asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Preferences changed: `config.rs` writes them (atomic write). `audio_sink` is the chosen output ("" none);
    /// `display_mode` is auto, mirror, extend or only, with `display_output` for only.
    /// `bitrate` is the Settings > Bitrate value in Mbps (0 Auto, else 20, 40, 80 or 150).
    SavePrefs { lang: String, text_scale: u32, auto_pad: bool, audio_sink: String, display_mode: String, display_output: String, bitrate: u32 },
    /// The stream bitrate in Mbps (0 Auto) for `Moonlight.conf` (`adapters/moonlight/bitrate.rs`). No answer.
    SetBitrate(u32),
    /// The Luna language code (`config::LANGS`) for the `language` key of `Moonlight.conf`
    /// (`adapters/moonlight/language.rs`): Moonlight's own menus follow the choice. No answer.
    SetLanguage(String),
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
    /// End the stream that runs: SIGTERM to the local `moonlight stream` (the game keeps running on the PC). Answer:
    /// `Event::StreamEnded` when it exits. Asked by the overlay's "End stream".
    EndStream,
    /// End the stream that runs (as `EndStream`), then `moonlight quit <address>` so the game closes on the PC. Answer:
    /// `Event::StreamEnded` after the quit. Asked by the overlay's "Quit game on the PC".
    QuitGame { address: String },
    /// Tell NetworkManager to reload its connection profiles (after the vault restored them). Answer: `Event::Network`.
    NetReloadConnections,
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
    /// Keep (true) or stop (false) the search that reconnects known controllers (item 14). It stays on until asked
    /// off; the owner reads the devices on each tick. It pairs nothing (item 61). Answer: `Event::Bluetooth`.
    BtAutoScan(bool),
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
    /// Restart `bluetooth.service` through systemd over D-Bus (after the vault restored the pairings). No event of its
    /// own: the next Bluetooth read shows the restart.
    BtRestart,
    /// Read the vault's state (the file on the boot pendrive, or why there is none). Answer: `Event::Vault`, or
    /// `Event::VaultFailed`.
    VaultRefresh,
    /// Decrypt the vault in memory and restore its allowed entries. Answer: `Event::VaultOpened`, then (on success)
    /// the core asks for `NetReloadConnections` and `BtRestart`.
    VaultOpen { password: Secret },
    /// Decrypt the vault in memory only, to check a password (nothing is restored). Answer: `Event::VaultChecked`.
    VaultCheck { password: Secret },
    /// Write the settings to the vault (`.tmp`, sync, `.bak`, rename). `create`: the first save, which is refused when
    /// a file is already there (`VaultError::Exists`). Answer: `Event::SettingsSaved`, or `Event::VaultFailed`.
    VaultSave { password: Secret, create: bool },
    /// Remove `conf.tar.enc`, `.bak` and `.tmp` from the boot pendrive; no password. Answer: `Event::Vault(None)`, or
    /// `Event::VaultFailed`.
    VaultDelete,
    /// Read the preferences file again (after a vault restore). Answer: `Event::Prefs`.
    PrefsRefresh,
    /// Read the System facts (`adapters/diag.rs`). Answer: `Event::System`.
    SystemRefresh,
    /// Save the diagnostics report (`diag.txt`) on the boot stick; no scan. Answer: `Event::Diagnostics`.
    GenerateDiagnostics,
    /// A Moonlight failure (list, pair or stream), with a short English reason: the diagnostics owner writes a
    /// `luna-logs/` file on the boot stick (network, probes, logs), rate limited there. No answer.
    SupportLog { reason: String },
}
