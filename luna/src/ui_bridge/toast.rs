//! Toasts drawn over the window (top right, under the header). The core keeps the queue (`core/toast.rs`); this file
//! turns it into the Slint model. The model is replaced only when the toasts change, so the entry animation runs once.
//! The text is in `ui/components/toasts.slint`.

use super::{MainWindow, ToastItem};
use crate::core::{Core, Toast, ToastKind};
use slint::{ModelRc, VecModel};
use std::cell::RefCell;

/// The code of each kind, read by `ui/components/toasts.slint` (its order is the order of `ToastKind`).
fn kind_code(kind: ToastKind) -> i32 {
    match kind {
        ToastKind::ControllerConnected => 0,
        ToastKind::ControllerDisconnected => 1,
        ToastKind::DeviceConnected => 2,
        ToastKind::DeviceDisconnected => 3,
        ToastKind::AudioOutput => 4,
        ToastKind::NetworkConnected => 5,
        ToastKind::NetworkLost => 6,
        ToastKind::SettingsSaved => 7,
        ToastKind::PowerOffFailed => 8,
        ToastKind::VaultSkipped => 9,
    }
}

pub fn draw(w: &MainWindow, core: &Core, drawn: &RefCell<Vec<Toast>>) {
    let now: Vec<Toast> = core.toasts().into_iter().cloned().collect();
    if *drawn.borrow() == now {
        return;
    }
    let items: Vec<ToastItem> = now
        .iter()
        .map(|t| ToastItem {
            kind: kind_code(t.kind),
            name: t.name.as_str().into(),
            battery: t.battery.map_or(-1, i32::from),
        })
        .collect();
    w.set_toasts(ModelRc::new(VecModel::from(items)));
    *drawn.borrow_mut() = now;
}
