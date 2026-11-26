//! Process entry: wires config, core, effect owners and the drawing bridge. No business rules here.

mod config;
mod core;
mod adapters;
mod input;
mod ui_bridge;

use crate::core::{Core, Request};

fn main() {
    let luna_config = std::env::var("LUNA_CONFIG").ok();
    let sys_path = config::system_config_path(luna_config.as_deref());
    let sys = config::load_system(&sys_path).unwrap_or_else(|e| {
        eprintln!("luna: config: {e}; using the default");
        config::SystemConfig::default()
    });

    let home = std::env::var("HOME").ok();
    let prefs_file = config::prefs_path(home.as_deref());
    let prefs = prefs_file.as_deref().map(config::load_prefs).unwrap_or_default();
    let core = Core::new(&prefs.lang, prefs.text_scale);

    let moonlight = adapters::moonlight::Settings {
        bin: sys.moonlight_bin.clone(),
        conf: config::moonlight_conf_path(home.as_deref(), &sys.moonlight_conf),
        pair_timeout: std::time::Duration::from_secs(sys.pair_timeout_s),
    };
    let (moonlight_tx, moonlight_events) = adapters::moonlight::spawn(moonlight);

    // Owner of prefs: writing goes through config.rs. Power off has no owner yet (slice 18).
    // Moonlight (hosts, pairing, apps, stream) goes to its owner thread.
    let sink = move |req: Request| match req {
        Request::SavePrefs { lang, text_scale } => {
            if let Some(path) = &prefs_file {
                if let Err(e) = config::save_prefs(path, &config::Prefs { lang, text_scale }) {
                    eprintln!("luna: prefs: {e}");
                }
            }
        }
        Request::PowerOff => eprintln!("luna: power off requested (no effect yet)"),
        Request::RefreshHosts
        | Request::ListApps { .. }
        | Request::Pair { .. }
        | Request::CancelPair
        | Request::Stream { .. } => {
            let _ = moonlight_tx.send(req);
        }
    };

    let input_link = input::spawn(sys.overlay_hold_ms);
    if let Err(e) = ui_bridge::run(core, &sys.renderer, sink, input_link, moonlight_events) {
        eprintln!("luna: {e}");
        std::process::exit(1);
    }
}
