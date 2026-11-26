//! Home screen: the host cards, the apps grid, and the message for the apps area (Slint decides the text).

use super::{AppItem, HostItem, MainWindow};
use crate::core::{AppsState, Core, APP_COLUMNS};
use slint::{ModelRc, VecModel};

pub fn draw(w: &MainWindow, core: &Core) {
    w.set_hosts(ModelRc::new(VecModel::from(
        core.hosts()
            .iter()
            .map(|h| HostItem {
                name: h.name.as_str().into(),
                online: h.online,
                paired: h.paired,
                chosen: core.selected() == Some(h.address.as_str()),
            })
            .collect::<Vec<_>>(),
    )));
    w.set_apps(ModelRc::new(VecModel::from(
        core.apps()
            .iter()
            .enumerate()
            .map(|(k, a)| AppItem {
                name: a.name.as_str().into(),
                row: (k / APP_COLUMNS) as i32,
                col: (k % APP_COLUMNS) as i32,
            })
            .collect::<Vec<_>>(),
    )));
    w.set_apps_state(match core.apps_state() {
        AppsState::Idle => 0,
        AppsState::Loading => 1,
        AppsState::Ready => 2,
        AppsState::Unreachable => 3,
        AppsState::Failed => 4,
    });
    w.set_stream_failed(core.stream_failed());
    w.set_auto_pad_banner(core.autopad_banner());
    w.set_auto_pad_name(core.autopad_notice().unwrap_or("").into());
}
