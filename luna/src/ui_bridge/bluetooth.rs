//! Bluetooth on the drawing side: the Settings row value, the list (its rows as the screen draws them), the device
//! screen (type, address, battery, state, its actions and the operation in progress) and the passkey prompt. Slint
//! decides the text; this maps the core's state to numbers and strings.

use super::{BtItem, MainWindow};
use crate::core::{BtRow, BtView, Core, DeviceAction};
use slint::{ModelRc, VecModel};

pub fn draw(w: &MainWindow, core: &Core) {
    let bt = core.bt();
    let snap = bt.snapshot();
    // Settings row: 0 no adapter, 1 adapter with nothing connected, 2 a device connected.
    let state = if !snap.adapter {
        0
    } else if snap.devices.iter().any(|d| d.connected) {
        2
    } else {
        1
    };
    w.set_bt_state(state);
    // Screen: 0 closed, 1 list, 2 device, 3 forget question (the .slint reads these numbers).
    w.set_bt_open(match (bt.is_open(), bt.view()) {
        (false, _) => 0,
        (true, BtView::List) => 1,
        (true, BtView::Detail(_)) => 2,
        (true, BtView::ConfirmForget(_)) => 3,
    });
    w.set_bt_adapter(snap.adapter);
    w.set_bt_scanning(snap.discovering);
    w.set_bt_focus(bt.focus() as i32);
    let rows: Vec<BtItem> = bt.rows().iter().enumerate().map(|(i, row)| list_item(core, row, i == bt.focus())).collect();
    w.set_bt_rows(ModelRc::new(VecModel::from(rows)));

    let shown = match bt.view() {
        BtView::Detail(a) | BtView::ConfirmForget(a) => Some(a.as_str()),
        BtView::List => None,
    };
    let device = shown.and_then(|a| bt.device(a));
    w.set_bt_name(device.map_or(String::new(), |d| label(&d.name, &d.address)).into());
    w.set_bt_address(device.map_or(String::new(), |d| d.address.clone()).into());
    w.set_bt_kind(device.map_or(3, |d| d.kind.code()));
    w.set_bt_battery(device.and_then(|d| d.battery).map_or(-1, i32::from));
    w.set_bt_device_state(device.map_or(0, device_state));
    let actions: Vec<i32> = shown.map_or(Vec::new(), |a| bt.actions(a).into_iter().map(DeviceAction::code).collect());
    w.set_bt_actions(ModelRc::new(VecModel::from(actions)));
    // The operation and its failure belong to the device on screen only.
    let for_shown = |op: Option<(&str, crate::core::BtOp)>| match (op, shown) {
        (Some((a, op)), Some(s)) if a == s => op.code(),
        _ => 0,
    };
    w.set_bt_busy(for_shown(bt.busy()));
    w.set_bt_failed(for_shown(bt.failed()));

    let prompt = bt.prompt().filter(|p| !p.answered);
    w.set_bt_prompt_open(prompt.is_some());
    if let Some(p) = prompt {
        let name = bt.device(&p.address).map_or(p.address.as_str(), |d| if d.name.is_empty() { d.address.as_str() } else { d.name.as_str() });
        w.set_bt_prompt_name(name.into());
        w.set_bt_prompt_code(p.code.as_str().into());
        w.set_bt_prompt_kind(p.kind.code());
    }
}

/// One row of the list: a group header (`kind` 0, `icon` is the group), a device (1) or a footer (2: `state` 0 search,
/// 1 stop, 2 unnamed devices off, 3 on).
fn list_item(core: &Core, row: &BtRow, focused: bool) -> BtItem {
    let bt = core.bt();
    let blank = |kind, state| BtItem { kind, title: "".into(), icon: 0, state, battery: -1, bars: 0, focused };
    match row {
        BtRow::Header(group) => BtItem { icon: group.code(), ..blank(0, 0) },
        BtRow::Device(i) => {
            let d = &bt.snapshot().devices[*i];
            BtItem {
                kind: 1,
                title: label(&d.name, &d.address).into(),
                icon: d.kind.code(),
                state: device_state(d),
                battery: d.battery.map_or(-1, i32::from),
                bars: d.rssi.map_or(0, bars),
                ..blank(1, 0)
            }
        }
        BtRow::Search => blank(2, if bt.snapshot().discovering { 1 } else { 0 }),
        BtRow::ShowUnnamed => blank(2, if bt.show_unnamed() { 3 } else { 2 }),
    }
}

/// A device's name, or its address when it sent no name.
fn label(name: &str, address: &str) -> String {
    if name.is_empty() { address.to_string() } else { name.to_string() }
}

/// 0 new, 1 paired, 2 connected (the .slint reads these numbers).
fn device_state(d: &crate::core::BtDevice) -> i32 {
    if d.connected {
        2
    } else if d.paired {
        1
    } else {
        0
    }
}

/// Signal (dBm) as the bars of the row: 1 to 4.
fn bars(rssi: i16) -> i32 {
    match rssi {
        -60..=i16::MAX => 4,
        -70..=-61 => 3,
        -80..=-71 => 2,
        _ => 1,
    }
}
