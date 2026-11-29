//! Reconnection of known controllers (item 14, narrowed by item 61). With no gamepad connected, no stream running, the
//! setting on and an adapter, the core asks the owner for a search that stays on, and connects the paired controllers
//! that are not connected yet. Nothing is paired here: a new device pairs only when the user picks it on the Bluetooth
//! screen, and the owner's agent refuses any pairing Luna did not start. Gamepads are counted by the input layer
//! (`pads`): the search stops when one appears and resumes when the count returns to zero. Pure: `nav.rs` calls
//! `autopad_sync` after each intent and each result.
//! Tests in `core/bluetooth/autopair/tests.rs`.

use super::super::types::{DeviceKind, Request};
use super::super::Core;
use std::time::Duration;

/// What the policy keeps: whether the search is asked for (`armed`, which is also the "No controller" banner).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AutoPad {
    armed: bool,
}

impl Core {
    /// Settings row 5: "Reconnect known controllers" (on by default; the pref keeps the name `auto_pad`).
    pub fn auto_pad(&self) -> bool {
        self.auto_pad
    }

    /// The time since Luna started (the bridge sets it; the autosave of the vault is timed on it).
    pub fn set_clock(&mut self, now: Duration) {
        self.clock = now;
    }

    /// Sets the setting from the preferences at start (Settings row 5 changes it in `settings.rs`).
    pub fn set_auto_pad(&mut self, on: bool) {
        self.auto_pad = on;
    }

    /// The "No controller" banner: shown while the search is on.
    pub fn autopad_banner(&self) -> bool {
        self.bt.auto.armed
    }

    /// The search is wanted: the setting is on, no gamepad is connected, no stream runs and there is an adapter.
    fn autopad_wanted(&self) -> bool {
        self.auto_pad && self.pads == 0 && self.playing.is_none() && self.bt.snapshot.adapter
    }

    /// The requests the policy makes now. When the search turns on: the paired controllers that are not connected
    /// are connected first, then the search is asked on. When it turns off: it is asked off.
    pub(in crate::core) fn autopad_sync(&mut self) -> Vec<Request> {
        let mut out = Vec::new();
        let wanted = self.autopad_wanted();
        let armed = self.bt.auto.armed;
        if wanted && !armed {
            self.bt.auto.armed = true;
            out.extend(
                self.bt
                    .snapshot
                    .devices
                    .iter()
                    .filter(|d| d.kind == DeviceKind::Controller && d.paired && !d.connected)
                    .map(|d| Request::BtConnect { address: d.address.clone() }),
            );
            out.push(Request::BtAutoScan(true));
        } else if !wanted && armed {
            self.bt.auto.armed = false;
            out.push(Request::BtAutoScan(false));
        }
        out
    }
}

#[cfg(test)]
mod tests;
