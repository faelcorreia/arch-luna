//! Audio on the drawing side: the Audio screen's rows (kind, state, names and volume) and its failure line. Slint
//! decides the text; this maps the core's rows to numbers and the device names. The row kinds are read by
//! `ui/screens/audio.slint`.

use super::{MainWindow, RowItem};
use crate::core::{AudioRow, AudioSnapshot, Core};
use slint::{ModelRc, VecModel};

pub fn draw(w: &MainWindow, core: &Core) {
    let audio = core.audio();
    w.set_audio_open(audio.is_open());
    w.set_audio_focus(audio.focus() as i32);
    w.set_audio_failed(audio.failed());
    let rows: Vec<RowItem> = audio.rows().iter().map(|row| row_item(audio.snapshot(), row)).collect();
    w.set_audio_rows(ModelRc::new(VecModel::from(rows)));
}

/// One row: 0 output (`on` the default), 1 HDMI profile (`on` in use, `value` its name), 2 volume (`value` percent),
/// 3 mute (`on` muted), 4 test sound, 5 Back to HDMI.
fn row_item(snap: &AudioSnapshot, row: &AudioRow) -> RowItem {
    let item = |kind: i32, on: bool, label: &str, value: &str| RowItem {
        kind,
        on,
        label: label.into(),
        value: value.into(),
    };
    match row {
        AudioRow::Sink(i) => match snap.sinks.get(*i) {
            Some(s) => item(0, snap.default.as_deref() == Some(s.name.as_str()), &s.description, ""),
            None => item(0, false, "", ""),
        },
        AudioRow::Profile => match snap.profiles.iter().find(|p| p.active) {
            Some(p) => item(1, true, "", &p.description),
            None => item(1, false, "", ""),
        },
        AudioRow::Volume => item(2, false, "", &snap.volume.to_string()),
        AudioRow::Mute => item(3, snap.muted, "", ""),
        AudioRow::Test => item(4, false, "", ""),
        AudioRow::BackToHdmi => item(5, false, "", ""),
    }
}
