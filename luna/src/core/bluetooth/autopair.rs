//! Auto-pairing of controllers (item 14). With no gamepad connected, no stream running, the setting on and an
//! adapter, the core asks the owner for a search that stays on, connects the known controllers first, and pairs each
//! new controller the search sees (`BtAutoPair`, one at a time, and a controller that failed is tried again only after
//! `RETRY_COOLDOWN`). The owner's agent accepts only a Just Works or a
//! confirmation for that device; a typed code still goes to the screen. A notice names the controller paired last,
//! until the next intent. Gamepads are counted by the input layer (`pads`): the search stops when one appears and
//! resumes when the count returns to zero. Pure: `nav.rs` calls `autopad_sync` after each intent and each result.
//! Tests in `core/bluetooth/autopair/tests.rs`.

use super::super::types::{BtOp, DeviceKind, Request};
use super::super::Core;
use std::time::Duration;

/// A controller whose pairing was asked is not asked again within this time (a failed one may be tried after it).
pub const RETRY_COOLDOWN: Duration = Duration::from_secs(15);

/// What the policy keeps: whether the search is asked for (`armed`), when each controller was last asked (`asked`),
/// the one being paired (`pending`), and the name of the one paired last (`notice`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AutoPad {
    armed: bool,
    asked: Vec<(String, Duration)>,
    pending: Option<String>,
    notice: Option<String>,
}

impl Core {
    /// Settings row 5: "Pair controllers by themselves" (on by default).
    pub fn auto_pad(&self) -> bool {
        self.auto_pad
    }

    /// The time since Luna started (the bridge sets it; the retries of a controller are timed on it).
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

    /// The name of the controller paired last, for the notice (it goes away with the next intent).
    pub fn autopad_notice(&self) -> Option<&str> {
        self.bt.auto.notice.as_deref()
    }

    /// The search is wanted: the setting is on, no gamepad is connected, no stream runs and there is an adapter.
    fn autopad_wanted(&self) -> bool {
        self.auto_pad && self.pads == 0 && self.playing.is_none() && self.bt.snapshot.adapter
    }

    /// The requests the policy makes now. When the search turns on: the paired controllers that are not connected
    /// are connected first, then the search is asked on. When it turns off: it is asked off. While it is on, the next
    /// new controller is paired (one at a time, not while another operation runs, and each controller at most once
    /// per `RETRY_COOLDOWN`, measured on the core's clock).
    pub(in crate::core) fn autopad_sync(&mut self) -> Vec<Request> {
        let mut out = Vec::new();
        let wanted = self.autopad_wanted();
        let armed = self.bt.auto.armed;
        let now = self.clock;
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
        if self.bt.auto.armed && self.bt.auto.pending.is_none() && self.bt.busy.is_none() {
            let cooling = |a: &str| self.bt.auto.asked.iter().any(|(x, t)| x == a && now < *t + RETRY_COOLDOWN);
            let next = self
                .bt
                .snapshot
                .devices
                .iter()
                .find(|d| d.kind == DeviceKind::Controller && !d.paired && !d.connected && !cooling(&d.address))
                .map(|d| d.address.clone());
            if let Some(address) = next {
                self.bt.auto.asked.retain(|(x, _)| *x != address);
                self.bt.auto.asked.push((address.clone(), now));
                self.bt.auto.pending = Some(address.clone());
                out.push(Request::BtAutoPair { address });
            }
        }
        out
    }

    /// Any intent takes the notice away.
    pub(in crate::core) fn autopad_clear_notice(&mut self) {
        self.bt.auto.notice = None;
    }

    /// The result of an operation. For the pairing the policy asked for it returns true (and sets the notice when it
    /// worked); for any other operation it returns false and changes nothing.
    pub(super) fn autopad_result(&mut self, address: &str, op: BtOp, ok: bool) -> bool {
        if op != BtOp::Pair || self.bt.auto.pending.as_deref() != Some(address) {
            return false;
        }
        self.bt.auto.pending = None;
        if ok {
            let name = self
                .bt
                .device(address)
                .filter(|d| !d.name.is_empty())
                .map_or_else(|| address.to_string(), |d| d.name.clone());
            self.bt.auto.notice = Some(name);
        }
        true
    }
}

#[cfg(test)]
mod tests;
