//! Process entry: wires config, core, effect owners and the drawing bridge. No business rules here.

use luna::{adapters, config, core};
mod input;
mod ui_bridge;

use crate::core::{Core, DisplayMode, Event, Prefs, Request};
use std::sync::mpsc;

fn main() {
    let luna_config = std::env::var("LUNA_CONFIG").ok();
    let sys_path = config::system_config_path(luna_config.as_deref());
    let sys = config::load_system(&sys_path).unwrap_or_else(|e| {
        eprintln!("luna: config: {e}; using the default");
        config::SystemConfig::default()
    });

    let home = std::env::var("HOME").ok();
    // `luna --save-log <reason>`: the Luna loop calls it when it gives up (`iso/build.sh`). It writes the support log
    // to the boot stick (`adapters/diag/support.rs`) and exits; no window opens.
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--save-log") {
        let settings = adapters::diag::Settings {
            moon_usb: sys.moon_usb.clone(),
            moonlight_conf: config::moonlight_conf_path(home.as_deref(), &sys.moonlight_conf),
        };
        let reason = args.get(2).map_or("luna did not stay up", String::as_str);
        if let Err(e) = adapters::diag::save_log(&settings, reason) {
            eprintln!("luna: support log not written: {e:?}");
            std::process::exit(1);
        }
        return;
    }
    let prefs_file = config::prefs_path(home.as_deref());
    let prefs = prefs_file.as_deref().map(config::load_prefs).unwrap_or_default();
    let mut core = Core::new(&prefs.lang, prefs.text_scale);
    core.set_auto_pad(prefs.auto_pad);
    core.set_bitrate(prefs.bitrate);
    core.set_stream_hint(std::time::Duration::from_millis(sys.stream_hint_ms));
    core.set_output_prefs(&prefs.audio_sink, &prefs.display_mode, &prefs.display_output);
    // Screenshot knob (scripts/shot.sh, SHOT_TOASTS=1): three toasts at start, for the capture.
    if std::env::var_os("LUNA_TOAST_DEMO").is_some() {
        core.demo_toasts();
    }

    let moonlight = adapters::moonlight::Settings {
        bin: sys.moonlight_bin.clone(),
        conf: config::moonlight_conf_path(home.as_deref(), &sys.moonlight_conf),
        pair_timeout: std::time::Duration::from_secs(sys.pair_timeout_s),
        list_timeout: std::time::Duration::from_secs(sys.list_timeout_s),
    };
    let (moonlight_tx, moonlight_events) = adapters::moonlight::spawn(moonlight);
    let network = adapters::network::Settings { boot_wait: std::time::Duration::from_secs(sys.network_timeout_s) };
    let (network_tx, network_events) = adapters::network::spawn(network);
    let (probe_tx, probe_events) = adapters::netprobe::spawn();
    let bluetooth = adapters::bluetooth::Settings {
        pair_timeout: std::time::Duration::from_secs(sys.bt_pair_timeout_s),
        connect_timeout: std::time::Duration::from_secs(sys.bt_connect_timeout_s),
        scan_for: std::time::Duration::from_secs(30),
    };
    let (bt_tx, bt_events) = adapters::bluetooth::spawn(bluetooth);
    // The audio owner keeps the `pactl subscribe` child; the guard lives until `main` returns, and then it is killed.
    let audio = adapters::audio::Settings { sink: prefs.audio_sink.clone() };
    let (audio_tx, audio_events, _audio_events) = adapters::audio::spawn(audio);
    let display = adapters::display::Settings {
        moon_display: sys.moon_display.clone(),
        initial: DisplayMode::from_pref(&prefs.display_mode, &prefs.display_output),
    };
    let (display_tx, display_events) = adapters::display::spawn(display);
    // Settings > System: the facts of the machine, and the report saved on the boot stick (time limits inside the owner).
    let diag = adapters::diag::Settings {
        moon_usb: sys.moon_usb.clone(),
        moonlight_conf: config::moonlight_conf_path(home.as_deref(), &sys.moonlight_conf),
    };
    let (diag_tx, diag_events) = adapters::diag::spawn(diag);
    // The vault (item 17): `moon-usb` mounts the located pendrive partition; the file work is inside the owner.
    let vault_settings = adapters::vault::Settings::from_env(sys.moon_usb.clone());
    let (vault_tx, vault_events) = adapters::vault::spawn(vault_settings);
    // The preferences are read again after a vault restore (`Request::PrefsRefresh`): the answer is an event.
    let (prefs_tx, prefs_events) = mpsc::channel::<Event>();
    // Power off (item 18): logind over D-Bus, asked after the save (`adapters/power.rs`); a refusal comes back as an event.
    let (power_ev_tx, power_events) = mpsc::channel::<Event>();
    let power_tx = adapters::power::spawn(power_ev_tx);

    // Owner of prefs: writing goes through config.rs. Moonlight (hosts, pairing, apps, stream) goes to its owner thread.
    let sink = move |req: Request| match req {
        Request::SavePrefs { lang, text_scale, auto_pad, audio_sink, display_mode, display_output, bitrate } => {
            if let Some(path) = &prefs_file {
                let prefs = config::Prefs { lang, text_scale, auto_pad, audio_sink, display_mode, display_output, bitrate };
                if let Err(e) = config::save_prefs(path, &prefs) {
                    eprintln!("luna: prefs: {e}");
                }
            }
        }
        Request::PrefsRefresh => {
            if let Some(path) = &prefs_file {
                let p = config::load_prefs(path);
                let prefs = Prefs {
                    lang: p.lang,
                    text_scale: p.text_scale,
                    auto_pad: p.auto_pad,
                    audio_sink: p.audio_sink,
                    display_mode: p.display_mode,
                    display_output: p.display_output,
                    bitrate: p.bitrate,
                };
                let _ = prefs_tx.send(Event::Prefs(prefs));
            }
        }
        Request::PowerOff => {
            let _ = power_tx.send(req);
        }
        Request::VaultRefresh
        | Request::VaultOpen { .. }
        | Request::VaultCheck { .. }
        | Request::VaultSave { .. }
        | Request::VaultDelete => {
            let _ = vault_tx.send(req);
        }
        Request::RefreshNetwork
        | Request::NetReloadConnections
        | Request::WifiScan
        | Request::WifiConnect { .. }
        | Request::WifiForget { .. }
        | Request::NetApply(_) => {
            let _ = network_tx.send(req);
        }
        Request::NetProbe { .. } => {
            let _ = probe_tx.send(req);
        }
        Request::BtRefresh
        | Request::BtScan(_)
        | Request::BtAutoScan(_)
        | Request::BtConnect { .. }
        | Request::BtDisconnect { .. }
        | Request::BtPair { .. }
        | Request::BtForget { .. }
        | Request::BtReply { .. }
        | Request::BtCancelPair { .. }
        | Request::BtRestart => {
            let _ = bt_tx.send(req);
        }
        Request::AudioRefresh
        | Request::AudioSetSink { .. }
        | Request::AudioSetProfile { .. }
        | Request::AudioSetVolume(_)
        | Request::AudioSetMute(_)
        | Request::AudioTestSound
        | Request::PreferAudioSink { .. } => {
            let _ = audio_tx.send(req);
        }
        Request::DisplayRefresh | Request::DisplayApply(_) => {
            let _ = display_tx.send(req);
        }
        Request::SystemRefresh | Request::GenerateDiagnostics | Request::SupportLog { .. } => {
            let _ = diag_tx.send(req);
        }
        Request::RefreshHosts
        | Request::ListApps { .. }
        | Request::Pair { .. }
        | Request::CancelPair
        | Request::Stream { .. }
        | Request::EndStream
        | Request::QuitGame { .. }
        | Request::SetBitrate(_)
        | Request::SetLanguage(_) => {
            let _ = moonlight_tx.send(req);
        }
    };

    let input_link = input::spawn(sys.overlay_hold_ms);
    // Test hook (ARCH.md, `LUNA_DEBUG_OVERLAY=<seconds>`): the overlay opens that long after a stream starts.
    let debug_overlay = std::env::var("LUNA_DEBUG_OVERLAY").ok().and_then(|s| s.parse::<u64>().ok()).map(std::time::Duration::from_secs);
    // The bitrate and the language follow the preferences at start (Auto removes the bitrate key); a restore sends
    // them again (`apply_prefs`).
    sink(Request::SetBitrate(prefs.bitrate));
    sink(Request::SetLanguage(prefs.lang.clone()));
    // The first refresh of the vault decides the first screen (password, language or the Home).
    for req in core.vault_start() {
        sink(req);
    }
    let events = vec![
        prefs_events,
        moonlight_events,
        network_events,
        probe_events,
        bt_events,
        audio_events,
        display_events,
        diag_events,
        vault_events,
        power_events,
    ];
    if let Err(e) = ui_bridge::run(core, &sys.renderer, sink, input_link, events, debug_overlay) {
        eprintln!("luna: {e}");
        std::process::exit(1);
    }
}
