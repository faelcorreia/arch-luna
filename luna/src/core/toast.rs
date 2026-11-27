//! Toasts (item 30): short feedback when a controller or device connects or disconnects, the audio output changes,
//! the network comes or goes, and settings are saved. Up to `VISIBLE` toasts are on screen, `LIFETIME` each; the rest
//! wait in order (`PENDING_MAX` of them, the others are dropped). The same event (kind and name) within `DEDUPE` is
//! dropped. Toasts never take focus or input: the bridge only draws them (`ui_bridge/toast.rs`). A toast raised during
//! a stream is dropped, not queued, while the Luna window is hidden behind Moonlight; with the overlay up (item 16)
//! the toasts show normally.
//!
//! Sources, one per kind of device: controllers come only from the input layer (gilrs knows the name and the charge,
//! and a controller over Bluetooth is also a gamepad, so its Bluetooth transition is not toasted: one toast per
//! controller). Other Bluetooth devices come from `bt.last_transition()`. The audio output and the network are compared
//! with their last read; the first read only sets the baseline. Text is in `ui/` (translated there), not here.
//! Tests in `core/toast/tests.rs`.

use super::types::{DeviceKind, Event, NetSnapshot};
use super::Core;
use std::collections::VecDeque;
use std::time::Duration;

/// Toasts on screen at once.
pub const VISIBLE: usize = 3;
/// How long a toast stays on screen, counted from when it gets a slot.
pub const LIFETIME: Duration = Duration::from_secs(4);
/// The same event (kind and name) is dropped within this time after its last accepted toast.
pub const DEDUPE: Duration = Duration::from_secs(2);
/// Toasts waiting for a slot; more than this are dropped.
pub const PENDING_MAX: usize = 8;

/// What the toast is about. The screen turns it into text (`ui/components/toasts.slint`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    ControllerConnected,
    ControllerDisconnected,
    DeviceConnected,
    DeviceDisconnected,
    AudioOutput,
    NetworkConnected,
    NetworkLost,
    SettingsSaved,
    /// Logind refused the power off, or could not be reached.
    PowerOffFailed,
    /// The stick did not answer in time: the boot goes on without the saved settings.
    VaultSkipped,
}

/// A toast. `name` is the controller, device, output or network (empty when there is none). `battery` is a
/// controller's charge in percent, when the input layer knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    pub kind: Kind,
    pub name: String,
    pub battery: Option<u8>,
}

/// The queue and the baselines it compares with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    /// On screen, with the time each one leaves (the core's clock).
    shown: Vec<(Toast, Duration)>,
    pending: VecDeque<Toast>,
    /// The last accepted toast of each event (kind, name, time), for the dedupe.
    last: Vec<(Kind, String, Duration)>,
    net_seen: bool,
    net_online: bool,
    /// The name of the network while it was up, for "Network lost".
    net_name: String,
    audio_seen: bool,
    /// The default output's name at the last read.
    audio_default: Option<String>,
}

impl State {
    /// Takes the expired toasts away and puts the waiting ones into the free slots. True when the screen changed.
    fn tick(&mut self, now: Duration) -> bool {
        let before = self.shown.len();
        self.shown.retain(|(_, until)| *until > now);
        let mut changed = self.shown.len() != before;
        while self.shown.len() < VISIBLE {
            let Some(toast) = self.pending.pop_front() else { break };
            self.shown.push((toast, now + LIFETIME));
            changed = true;
        }
        changed
    }
}

impl Core {
    /// The toasts on screen, oldest first.
    pub fn toasts(&self) -> Vec<&Toast> {
        self.toasts.shown.iter().map(|(t, _)| t).collect()
    }

    /// Takes the expired toasts away (the bridge calls it on each tick). True when the screen must be drawn again.
    pub fn expire_toasts(&mut self) -> bool {
        let now = self.clock;
        self.toasts.tick(now)
    }

    /// A gamepad connected or disconnected (from the input layer). The battery is kept for a connection only.
    pub fn toast_pad(&mut self, connected: bool, name: &str, battery: Option<u8>) {
        if connected {
            self.push_toast(Kind::ControllerConnected, name, battery);
        } else {
            self.push_toast(Kind::ControllerDisconnected, name, None);
        }
    }

    /// Three toasts, one of each source, for the screenshot knob (`LUNA_TOAST_DEMO`, set by `scripts/shot.sh`).
    pub fn demo_toasts(&mut self) {
        self.push_toast(Kind::ControllerConnected, "Xbox 360 Controller", Some(80));
        self.push_toast(Kind::DeviceConnected, "Headset", None);
        self.push_toast(Kind::AudioOutput, "HDMI", None);
    }

    /// Before the event is routed: the network, the audio output and the settings save are read from the event itself.
    pub(super) fn toast_observe(&mut self, event: &Event) {
        match event {
            Event::Network(snapshot) => self.toast_network(snapshot),
            Event::Audio(snapshot) => {
                let st = &mut self.toasts;
                let (seen, before) = (st.audio_seen, st.audio_default.take());
                st.audio_seen = true;
                st.audio_default = snapshot.default.clone();
                let description = snapshot
                    .default_sink()
                    .map(|s| s.description.clone())
                    .or_else(|| snapshot.default.clone());
                if let (true, Some(name)) = (seen, description) {
                    if snapshot.default != before {
                        self.push_toast(Kind::AudioOutput, &name, None);
                    }
                }
            }
            Event::SettingsSaved => self.push_toast(Kind::SettingsSaved, "", None),
            Event::PowerFailed => self.push_toast(Kind::PowerOffFailed, "", None),
            _ => {}
        }
    }

    /// A toast that has no event of its own (the vault's wait ran out): `Kind` and no name.
    pub(super) fn toast_notice(&mut self, kind: Kind) {
        self.push_toast(kind, "", None);
    }

    /// After a Bluetooth connect or disconnect was routed: the transition the Bluetooth state kept. A controller is
    /// left to the input layer (see the module comment).
    pub(super) fn toast_bt_transition(&mut self) {
        let Some(t) = self.bt.last_transition().cloned() else { return };
        if t.kind == DeviceKind::Controller {
            return;
        }
        let kind = if t.connected { Kind::DeviceConnected } else { Kind::DeviceDisconnected };
        self.push_toast(kind, &t.name, None);
    }

    fn toast_network(&mut self, snapshot: &NetSnapshot) {
        let online = snapshot.connectivity.online();
        let name = snapshot
            .link
            .as_ref()
            .map(|l| l.name.clone())
            .or_else(|| snapshot.connected.clone())
            .unwrap_or_default();
        let st = &mut self.toasts;
        let (seen, was_online) = (st.net_seen, st.net_online);
        st.net_seen = true;
        st.net_online = online;
        if online {
            st.net_name = name.clone();
        }
        let lost = st.net_name.clone();
        if seen && online != was_online {
            if online {
                self.push_toast(Kind::NetworkConnected, &name, None);
            } else {
                self.push_toast(Kind::NetworkLost, &lost, None);
            }
        }
    }

    /// Puts a toast on screen, waits for a slot, or drops it: nothing while the window is hidden for a stream, nothing for the same event
    /// within `DEDUPE`, nothing past `PENDING_MAX` waiting. Focus and input are not touched.
    fn push_toast(&mut self, kind: Kind, name: &str, battery: Option<u8>) {
        if self.luna_hidden() {
            return;
        }
        let now = self.clock;
        self.toasts.tick(now);
        let st = &mut self.toasts;
        st.last.retain(|(_, _, t)| now < *t + DEDUPE);
        if st.last.iter().any(|(k, n, _)| *k == kind && n == name) {
            return;
        }
        st.last.push((kind, name.to_string(), now));
        let toast = Toast { kind, name: name.to_string(), battery };
        if st.shown.len() < VISIBLE && st.pending.is_empty() {
            st.shown.push((toast, now + LIFETIME));
        } else if st.pending.len() < PENDING_MAX {
            st.pending.push_back(toast);
        }
    }
}

#[cfg(test)]
mod tests;
