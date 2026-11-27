//! Settings > Save settings on the drawing side (item 18): the explanation and the saving view, the focus, the reason of
//! the last try and what the password needs. The text is in `screens/save.slint`.

use super::{MainWindow, SaveInfo};
use crate::core::{Core, Need, Phase, SaveError};

pub fn draw(w: &MainWindow, core: &Core) {
    let save = core.vault().save();
    w.set_save(SaveInfo {
        // 0 closed, 1 explanation, 2 saving.
        view: match save.phase() {
            Phase::Closed => 0,
            Phase::Explain => 1,
            Phase::Busy => 2,
        },
        focus: save.focus() as i32,
        // 0 none, 1 the passwords differ, 2 empty, 3 wrong password, 4 the write failed.
        error: match save.error() {
            None => 0,
            Some(SaveError::Mismatch) => 1,
            Some(SaveError::Empty) => 2,
            Some(SaveError::WrongPassword) => 3,
            Some(SaveError::Failed) => 4,
        },
        // 0 nothing to type, 1 a new password, 2 the current one.
        need: match save.need() {
            Need::Nothing => 0,
            Need::Create => 1,
            Need::Current => 2,
        },
    });
}
