//! Config: reads `/etc/luna/config.toml` (or `LUNA_CONFIG`) and `~/.config/luna/prefs.toml`.
//! Takes and returns raw values; does not import core or adapters.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const SYSTEM_CONFIG_DEFAULT: &str = "/etc/luna/config.toml";
pub const RENDERERS: [&str; 3] = ["auto", "femtovg", "software"];
/// The UI languages of item 26 (first batch), in the order the selectors show them. Each one has a catalog in
/// `luna/i18n/<code>/LC_MESSAGES/luna.po`; `luna/tests/i18n.rs` fails when one is missing a string.
pub const LANGS: [&str; 8] = ["en", "pt_BR", "es", "ru", "de", "fr", "pl", "tr"];
/// Native name of each `LANGS` entry (the language rows show these; no translation).
pub const LANG_NAMES: [&str; 8] = [
    "English",
    "Português (Brasil)",
    "Español",
    "Русский",
    "Deutsch",
    "Français",
    "Polski",
    "Türkçe",
];
pub const SCALES: [u32; 3] = [100, 125, 150];
/// Screen modes the preference may hold (`core::DisplayMode::from_pref` reads them).
pub const DISPLAY_MODES: [&str; 4] = ["auto", "mirror", "extend", "only"];
/// Settings > Bitrate in Mbps: Auto (0, Moonlight computes it), then the four values the Settings row offers.
pub const BITRATES: [u32; 5] = [0, 20, 40, 80, 150];
/// Language not set (no prefs yet): the UI shows English. Same value as `core::LANG_UNSET`.
pub const LANG_UNSET: &str = "";

/// Index of `lang` in `LANGS` (0, English, for a code that is not in it: the UI shows English).
pub fn lang_index(lang: &str) -> usize {
    LANGS.iter().position(|l| *l == lang).unwrap_or(0)
}

/// `/etc/luna/config.toml`: installed by the ISO build, read-only at runtime.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct SystemConfig {
    pub moonlight_bin: String,
    /// `Moonlight.conf` path. Empty means the Moonlight default under HOME (see `moonlight_conf_path`).
    pub moonlight_conf: String,
    pub renderer: String,
    /// How long Select+Start must be held to open the overlay (ms).
    pub overlay_hold_ms: u64,
    /// How long `moonlight pair` may run before it is killed and the PC is reported as not answering (s).
    pub pair_timeout_s: u64,
    /// How long the apps request (`/applist`) of a host may run before it is reported as no answer (s).
    pub list_timeout_s: u64,
    /// Seconds without a network connection at boot before the Wi-Fi screen opens (0 turns it off).
    pub network_timeout_s: u64,
    /// How long a Bluetooth pairing may take (passkey, confirmation and BlueZ's steps) (s).
    pub bt_pair_timeout_s: u64,
    /// How long a Bluetooth connect or disconnect may take (s).
    pub bt_connect_timeout_s: u64,
    /// How long the band with the quit keys stays over Moonlight when a stream starts (ms; 0 turns it off).
    pub stream_hint_ms: u64,
    /// The `moon-display` script (screen modes). A bare name is looked up in PATH.
    pub moon_display: String,
    /// The `moon-usb` script (the vault mounts the pendrive partition with it). A bare name is looked up in PATH.
    pub moon_usb: String,
}

impl Default for SystemConfig {
    fn default() -> Self {
        SystemConfig {
            moonlight_bin: "moonlight".into(),
            moonlight_conf: String::new(),
            renderer: "auto".into(),
            overlay_hold_ms: 2000,
            pair_timeout_s: 120,
            list_timeout_s: 10,
            network_timeout_s: 10,
            bt_pair_timeout_s: 60,
            bt_connect_timeout_s: 20,
            stream_hint_ms: 5000,
            moon_display: "moon-display".into(),
            moon_usb: "moon-usb".into(),
        }
    }
}

/// `~/.config/luna/prefs.toml`: Luna preferences, written by Luna itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub lang: String,
    pub text_scale: u32,
    /// "Reconnect known controllers" (item 14, the pref keeps its name): on when the file does not say.
    pub auto_pad: bool,
    /// The chosen audio output (its PulseAudio name); "" when none was chosen.
    pub audio_sink: String,
    /// Screen mode: auto, mirror, extend or only (with `display_output`). Auto when the file does not say.
    pub display_mode: String,
    pub display_output: String,
    /// Settings > Bitrate in Mbps: 0 Auto (the key is removed from `Moonlight.conf`), else 20, 40, 80 or 150.
    pub bitrate: u32,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            lang: LANG_UNSET.into(),
            text_scale: SCALES[0],
            auto_pad: true,
            audio_sink: String::new(),
            display_mode: "auto".into(),
            display_output: String::new(),
            bitrate: BITRATES[0],
        }
    }
}

/// `LUNA_CONFIG` wins; without it, the ISO path.
pub fn system_config_path(luna_config_env: Option<&str>) -> PathBuf {
    match luna_config_env {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => PathBuf::from(SYSTEM_CONFIG_DEFAULT),
    }
}

/// `$HOME/.config/luna/prefs.toml`; without HOME there is nowhere to write, so it returns `None`.
pub fn prefs_path(home: Option<&str>) -> Option<PathBuf> {
    match home {
        Some(h) if !h.is_empty() => Some(Path::new(h).join(".config/luna/prefs.toml")),
        _ => None,
    }
}

/// The configured `Moonlight.conf` wins; without it, the Moonlight default under HOME, and without HOME `None`.
pub fn moonlight_conf_path(home: Option<&str>, configured: &str) -> Option<PathBuf> {
    if !configured.is_empty() {
        return Some(PathBuf::from(configured));
    }
    match home {
        Some(h) if !h.is_empty() => Some(Path::new(h).join(".config/Moonlight Game Streaming Project/Moonlight.conf")),
        _ => None,
    }
}

/// Missing file means the default. Unknown renderer is an error (the bridge falls back to `auto`).
pub fn load_system(path: &Path) -> Result<SystemConfig, String> {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(SystemConfig::default()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let cfg: SystemConfig = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if !RENDERERS.contains(&cfg.renderer.as_str()) {
        return Err(format!("unknown renderer: {}", cfg.renderer));
    }
    if cfg.overlay_hold_ms == 0 {
        return Err("overlay_hold_ms must be greater than zero".into());
    }
    if cfg.pair_timeout_s == 0 {
        return Err("pair_timeout_s must be greater than zero".into());
    }
    if cfg.list_timeout_s == 0 {
        return Err("list_timeout_s must be greater than zero".into());
    }
    Ok(cfg)
}

/// Missing or unreadable file means the default; values outside the list become the default.
pub fn load_prefs(path: &Path) -> Prefs {
    let parsed: Prefs = match fs::read_to_string(path) {
        Ok(t) => toml::from_str(&t).unwrap_or_default(),
        Err(_) => return Prefs::default(),
    };
    Prefs {
        lang: if LANGS.contains(&parsed.lang.as_str()) { parsed.lang } else { LANG_UNSET.into() },
        text_scale: if SCALES.contains(&parsed.text_scale) { parsed.text_scale } else { SCALES[0] },
        auto_pad: parsed.auto_pad,
        audio_sink: parsed.audio_sink,
        display_mode: if DISPLAY_MODES.contains(&parsed.display_mode.as_str()) { parsed.display_mode } else { "auto".into() },
        display_output: parsed.display_output,
        bitrate: if BITRATES.contains(&parsed.bitrate) { parsed.bitrate } else { BITRATES[0] },
    }
}

/// Atomic write: `.tmp`, sync, then rename over the file.
pub fn save_prefs(path: &Path, prefs: &Prefs) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let text = toml::to_string(prefs).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let tmp = path.with_extension("toml.tmp");
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("luna-config-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn system_config_path_honors_luna_config() {
        assert_eq!(system_config_path(None), PathBuf::from("/etc/luna/config.toml"));
        assert_eq!(system_config_path(Some("")), PathBuf::from("/etc/luna/config.toml"));
        assert_eq!(system_config_path(Some("/x/c.toml")), PathBuf::from("/x/c.toml"));
    }

    #[test]
    fn prefs_path_comes_from_home() {
        assert_eq!(prefs_path(Some("/home/u")), Some(PathBuf::from("/home/u/.config/luna/prefs.toml")));
        assert_eq!(prefs_path(None), None);
    }

    #[test]
    fn the_language_list_and_the_native_names_line_up() {
        assert_eq!(LANGS.len(), LANG_NAMES.len());
        assert_eq!(LANGS[0], "en", "unset shows English: the picker starts there");
        assert_eq!(lang_index("pt_BR"), 1);
        assert_eq!(lang_index("tr"), 7);
        assert_eq!(lang_index(""), 0, "not set shows English");
        assert_eq!(lang_index("xx"), 0, "an unknown code shows English too");
    }

    #[test]
    fn moonlight_conf_comes_from_config_or_home() {
        assert_eq!(
            moonlight_conf_path(Some("/home/u"), ""),
            Some(PathBuf::from("/home/u/.config/Moonlight Game Streaming Project/Moonlight.conf"))
        );
        assert_eq!(moonlight_conf_path(Some("/home/u"), "/x/Moonlight.conf"), Some(PathBuf::from("/x/Moonlight.conf")));
        assert_eq!(moonlight_conf_path(None, ""), None);
    }

    #[test]
    fn missing_system_config_uses_default() {
        let d = tmp_dir("sys-missing");
        assert_eq!(load_system(&d.join("missing.toml")).unwrap(), SystemConfig::default());
        assert_eq!(SystemConfig::default().moon_display, "moon-display");
        assert_eq!(SystemConfig::default().moon_usb, "moon-usb");
    }

    #[test]
    fn system_reads_renderer_and_rejects_unknown() {
        let d = tmp_dir("sys-renderer");
        let ok = d.join("ok.toml");
        fs::write(&ok, "renderer = \"software\"\nmoonlight_bin = \"/usr/bin/moonlight\"\n").unwrap();
        let cfg = load_system(&ok).unwrap();
        assert_eq!((cfg.renderer.as_str(), cfg.moonlight_bin.as_str()), ("software", "/usr/bin/moonlight"));
        let bad = d.join("bad.toml");
        fs::write(&bad, "renderer = \"vulkan\"\n").unwrap();
        assert!(load_system(&bad).is_err());
    }

    #[test]
    fn system_reads_overlay_hold_and_rejects_zero() {
        let d = tmp_dir("sys-overlay");
        assert_eq!(load_system(&d.join("missing.toml")).unwrap().overlay_hold_ms, 2000);
        let ok = d.join("ok.toml");
        fs::write(&ok, "overlay_hold_ms = 1500\n").unwrap();
        assert_eq!(load_system(&ok).unwrap().overlay_hold_ms, 1500);
        let zero = d.join("zero.toml");
        fs::write(&zero, "overlay_hold_ms = 0\n").unwrap();
        assert!(load_system(&zero).is_err());
    }

    #[test]
    fn system_reads_pair_timeout_and_rejects_zero() {
        let d = tmp_dir("sys-pair-timeout");
        assert_eq!(load_system(&d.join("missing.toml")).unwrap().pair_timeout_s, 120);
        let ok = d.join("ok.toml");
        fs::write(&ok, "pair_timeout_s = 30\n").unwrap();
        assert_eq!(load_system(&ok).unwrap().pair_timeout_s, 30);
        let zero = d.join("zero.toml");
        fs::write(&zero, "pair_timeout_s = 0\n").unwrap();
        assert!(load_system(&zero).is_err());
    }

    #[test]
    fn system_reads_list_timeout_and_rejects_zero() {
        let d = tmp_dir("sys-list-timeout");
        assert_eq!(load_system(&d.join("missing.toml")).unwrap().list_timeout_s, 10);
        let ok = d.join("ok.toml");
        fs::write(&ok, "list_timeout_s = 5\n").unwrap();
        assert_eq!(load_system(&ok).unwrap().list_timeout_s, 5);
        let zero = d.join("zero.toml");
        fs::write(&zero, "list_timeout_s = 0\n").unwrap();
        assert!(load_system(&zero).is_err());
    }

    #[test]
    fn missing_or_invalid_prefs_use_default() {
        let d = tmp_dir("prefs-invalid");
        assert_eq!(load_prefs(&d.join("missing.toml")), Prefs::default());
        let p = d.join("prefs.toml");
        fs::write(&p, "lang = \"xx\"\ntext_scale = 300\n").unwrap();
        assert_eq!(load_prefs(&p), Prefs::default());
        fs::write(&p, "lang = \"en\"\ntext_scale = 125\n").unwrap();
        assert_eq!(
            load_prefs(&p),
            Prefs { lang: "en".into(), text_scale: 125, ..Prefs::default() },
            "no key: auto_pad on, no output, auto screens"
        );
        fs::write(&p, "auto_pad = false\n").unwrap();
        assert!(!load_prefs(&p).auto_pad);
    }

    #[test]
    fn unknown_display_mode_becomes_auto_and_audio_output_is_kept() {
        let d = tmp_dir("prefs-display");
        let p = d.join("prefs.toml");
        fs::write(&p, "display_mode = \"vulkan\"\naudio_sink = \"x\"\n").unwrap();
        let loaded = load_prefs(&p);
        assert_eq!((loaded.display_mode.as_str(), loaded.audio_sink.as_str()), ("auto", "x"));
        fs::write(&p, "display_mode = \"mirror\"\n").unwrap();
        assert_eq!(load_prefs(&p).display_mode, "mirror");
    }

    #[test]
    fn a_bitrate_outside_the_list_is_auto() {
        let d = tmp_dir("prefs-bitrate");
        let p = d.join("prefs.toml");
        fs::write(&p, "bitrate = 60\n").unwrap();
        assert_eq!(load_prefs(&p).bitrate, 0);
        fs::write(&p, "bitrate = 40\n").unwrap();
        assert_eq!(load_prefs(&p).bitrate, 40);
        assert_eq!(load_prefs(&p).text_scale, 100, "the other keys keep their defaults");
    }

    #[test]
    fn prefs_save_atomically_and_round_trip() {
        let d = tmp_dir("prefs-roundtrip");
        let p = d.join("luna").join("prefs.toml");
        let prefs = Prefs {
            lang: "en".into(),
            text_scale: 150,
            auto_pad: false,
            audio_sink: "alsa_output.hdmi".into(),
            display_mode: "only".into(),
            display_output: "HDMI-1".into(),
            bitrate: 80,
        };
        save_prefs(&p, &prefs).unwrap();
        assert_eq!(load_prefs(&p), prefs);
        assert!(!p.with_extension("toml.tmp").exists(), "the .tmp is gone after the rename");
    }
}
