//! Network on the drawing side: the header icon, the Settings row value, and the Wi-Fi screen (its list, focus,
//! status). Slint decides the text; this maps the core's state to numbers and strings.

use super::{MainWindow, WifiItem};
use crate::core::{Core, Opened, WifiStatus};
use slint::{ModelRc, VecModel};

pub fn draw(w: &MainWindow, core: &Core) {
    let net = core.net();
    let snapshot = net.snapshot();
    let connected = snapshot.connected.as_deref();
    w.set_net_online(snapshot.connectivity.online());
    w.set_wifi_adapter(snapshot.wifi);
    w.set_wifi_ssid(connected.unwrap_or("").into());
    // 0 closed, 1 opened at boot, 2 opened from Settings (the .slint reads these numbers).
    w.set_wifi_open(match net.screen() {
        None => 0,
        Some(Opened::Boot) => 1,
        Some(Opened::Settings) => 2,
    });
    w.set_wifi_focus(net.focus() as i32);
    w.set_wifi_status(match net.status() {
        WifiStatus::Idle => 0,
        WifiStatus::Connecting => 1,
        WifiStatus::Connected => 2,
        WifiStatus::Failed => 3,
    });
    w.set_wifi_attempt(net.attempt().unwrap_or("").into());
    let items: Vec<WifiItem> = snapshot
        .networks
        .iter()
        .map(|n| WifiItem {
            ssid: n.ssid.as_str().into(),
            bars: bars(n.strength),
            secured: n.secured,
            saved: n.saved,
            connected: connected == Some(n.ssid.as_str()),
        })
        .collect();
    w.set_wifi_networks(ModelRc::new(VecModel::from(items)));
}

/// Signal strength (0 to 100) as the bars of the row: 1 to 4.
fn bars(strength: u8) -> i32 {
    match strength {
        0..=24 => 1,
        25..=49 => 2,
        50..=74 => 3,
        _ => 4,
    }
}
