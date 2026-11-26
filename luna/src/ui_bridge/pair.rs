//! Pairing screen state: which screen is open, the host name, and the PIN. The screen itself is in
//! `ui/screens/pair.slint`, drawn over the tabs by the shell.

use super::MainWindow;
use crate::core::{Core, PairState};

pub fn draw(w: &MainWindow, core: &Core) {
    // 0 none, 1 waiting for the PIN on the PC, 2 paired, 3 failed, 4 timed out, 5 asking to cancel
    // (the .slint reads these numbers).
    let (state, name, pin) = match core.pairing() {
        PairState::Idle => (0, "", ""),
        PairState::Waiting { name, pin, asking_cancel: false, .. } => (1, name.as_str(), pin.as_deref().unwrap_or("")),
        PairState::Waiting { name, .. } => (5, name.as_str(), ""),
        PairState::Done { name, .. } => (2, name.as_str(), ""),
        PairState::Failed { name, .. } => (3, name.as_str(), ""),
        PairState::TimedOut { name, .. } => (4, name.as_str(), ""),
    };
    w.set_pair_state(state);
    w.set_pair_host(name.into());
    w.set_pair_pin(pin.into());
}
