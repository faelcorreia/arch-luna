//! Entrada do processo: liga config, core e ponte de desenho. Sem regra de negocio aqui.

mod config;
mod core;
mod input;
mod ui_bridge;

use crate::core::{Core, Request};

fn main() {
    let luna_config = std::env::var("LUNA_CONFIG").ok();
    let sys_path = config::system_config_path(luna_config.as_deref());
    let sys = config::load_system(&sys_path).unwrap_or_else(|e| {
        eprintln!("luna: config: {e}; usando o padrao");
        config::SystemConfig::default()
    });

    let home = std::env::var("HOME").ok();
    let prefs_file = config::prefs_path(home.as_deref());
    let prefs = prefs_file.as_deref().map(config::load_prefs).unwrap_or_default();
    let core = Core::new(&prefs.lang, prefs.text_scale);

    // Dono das prefs: a gravacao passa por config.rs. Desligar ainda nao tem dono (fatia 18).
    let sink = move |req: Request| match req {
        Request::SavePrefs { lang, text_scale } => {
            if let Some(path) = &prefs_file {
                if let Err(e) = config::save_prefs(path, &config::Prefs { lang, text_scale }) {
                    eprintln!("luna: prefs: {e}");
                }
            }
        }
        Request::PowerOff => eprintln!("luna: desligar pedido (ainda sem efeito)"),
    };

    let input_link = input::spawn(sys.overlay_hold_ms);
    if let Err(e) = ui_bridge::run(core, &sys.renderer, sink, input_link) {
        eprintln!("luna: {e}");
        std::process::exit(1);
    }
}
