//! Display on the drawing side: the screens (name, connected, mode in use), the rows and the failure line. Slint
//! decides the text (`ui/screens/display.slint`); the row kinds are 0 mirror, 1 extend, 2 only (`label` the screen),
//! 3 detect again, and `on` is the mode in use.

use super::{DisplayItem, MainWindow, RowItem};
use crate::core::{Core, DisplayRow};
use slint::{ModelRc, VecModel};

pub fn draw(w: &MainWindow, core: &Core) {
    let display = core.display();
    w.set_display_open(display.is_open());
    w.set_display_focus(display.focus() as i32);
    w.set_display_failed(display.failed());
    let outputs: Vec<DisplayItem> = display
        .snapshot()
        .outputs
        .iter()
        .map(|o| DisplayItem { name: o.name.as_str().into(), connected: o.connected, mode: o.mode.clone().unwrap_or_default().into() })
        .collect();
    w.set_display_outputs(ModelRc::new(VecModel::from(outputs)));
    let rows: Vec<RowItem> = display
        .rows()
        .iter()
        .map(|row| {
            let on = display.is_current(row);
            let (kind, label) = match row {
                DisplayRow::Mirror => (0, String::new()),
                DisplayRow::Extend => (1, String::new()),
                DisplayRow::Only(i) => (2, display.snapshot().outputs.get(*i).map_or(String::new(), |o| o.name.clone())),
                DisplayRow::Detect => (3, String::new()),
            };
            RowItem { kind, on, label: label.into(), value: "".into() }
        })
        .collect();
    w.set_display_rows(ModelRc::new(VecModel::from(rows)));
}
