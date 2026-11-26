//! Bluetooth in the core: the list of devices (grouped by type, connected first), the device screen (its actions,
//! Forget with confirmation), the passkey or confirmation prompt, and the owner's results. Pure: the owner
//! `adapters/bluetooth.rs` does the I/O. The screens are `ui/screens/bluetooth.slint` and `ui/screens/passkey.slint`.
//! Tests in `core/bluetooth/tests.rs`. The auto-pairing of controllers (item 14) is `bluetooth/autopair.rs`.

mod autopair;

use super::types::{Action, BtDevice, BtOp, BtSnapshot, DeviceKind, Event, Focus, PromptKind, Request};
use super::Core;
pub use autopair::AutoPad;

/// Which screen of Bluetooth is shown: the list, a device (its actions), or the Forget confirmation of a device.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    List,
    Detail(String),
    ConfirmForget(String),
}

/// One row of the list. Headers are not focusable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Header(DeviceKind),
    /// Index into the snapshot's devices.
    Device(usize),
    /// Starts a search, or stops the one running.
    Search,
    /// Toggles the devices that sent no name (shown during a search only).
    ShowUnnamed,
}

/// An action on a device's screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceAction {
    Connect,
    Disconnect,
    Pair,
    Forget,
}

impl DeviceAction {
    /// The number the .slint files read (`actions`): 0 connect, 1 disconnect, 2 pair, 3 forget.
    pub fn code(self) -> i32 {
        match self {
            DeviceAction::Connect => 0,
            DeviceAction::Disconnect => 1,
            DeviceAction::Pair => 2,
            DeviceAction::Forget => 3,
        }
    }
}

/// The passkey or confirmation shown on screen. `answered` once B or A was sent: it waits for the owner's result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub address: String,
    pub code: String,
    pub kind: PromptKind,
    pub answered: bool,
}

/// The last connect or disconnect seen by a read. The toasts read it (`toast.rs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transition {
    pub address: String,
    pub name: String,
    pub kind: DeviceKind,
    pub connected: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BtState {
    snapshot: BtSnapshot,
    open: bool,
    view: View,
    /// Focus: the row of the list, the action of the device, or the answer of the confirmation (0 yes, 1 no).
    focus: usize,
    show_unnamed: bool,
    /// An operation in progress (a pairing, a connect...): the device screen says so, and no new one starts.
    busy: Option<(String, BtOp)>,
    /// The last operation that failed, for the device screen.
    failed: Option<(String, BtOp)>,
    prompt: Option<Prompt>,
    transition: Option<Transition>,
    /// The auto-pairing of controllers (item 14): the search asked for, the controller being paired.
    auto: AutoPad,
}

impl BtState {
    pub fn snapshot(&self) -> &BtSnapshot {
        &self.snapshot
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn view(&self) -> &View {
        &self.view
    }

    pub fn focus(&self) -> usize {
        self.focus
    }

    pub fn show_unnamed(&self) -> bool {
        self.show_unnamed
    }

    pub fn busy(&self) -> Option<(&str, BtOp)> {
        self.busy.as_ref().map(|(a, op)| (a.as_str(), *op))
    }

    pub fn failed(&self) -> Option<(&str, BtOp)> {
        self.failed.as_ref().map(|(a, op)| (a.as_str(), *op))
    }

    pub fn prompt(&self) -> Option<&Prompt> {
        self.prompt.as_ref()
    }

    /// The last connect or disconnect seen by a read.
    pub fn last_transition(&self) -> Option<&Transition> {
        self.transition.as_ref()
    }

    pub fn device(&self, address: &str) -> Option<&BtDevice> {
        self.snapshot.devices.iter().find(|d| d.address == address)
    }

    /// The list: groups in order (headers), each device once, then Search and ShowUnnamed. Empty without an adapter.
    /// Inside a group: connected, then paired, then the new ones by signal. Devices with no name are left out
    /// unless paired or connected, or the option shows them.
    pub fn rows(&self) -> Vec<Row> {
        if !self.snapshot.adapter {
            return Vec::new();
        }
        let mut rows = Vec::new();
        for group in DeviceKind::GROUPS {
            let mut members: Vec<usize> = self
                .snapshot
                .devices
                .iter()
                .enumerate()
                .filter(|(_, d)| d.kind == group)
                .filter(|(_, d)| d.paired || d.connected || !d.name.is_empty() || self.show_unnamed)
                .map(|(i, _)| i)
                .collect();
            if members.is_empty() {
                continue;
            }
            members.sort_by_key(|&i| {
                let d = &self.snapshot.devices[i];
                let rank = if d.connected { 0 } else if d.paired { 1 } else { 2 };
                (rank, std::cmp::Reverse(d.rssi.unwrap_or(i16::MIN)))
            });
            rows.push(Row::Header(group));
            rows.extend(members.into_iter().map(Row::Device));
        }
        rows.push(Row::Search);
        rows.push(Row::ShowUnnamed);
        rows
    }

    /// The actions of a device: a new device pairs; a paired one connects or disconnects, and can be forgotten.
    pub fn actions(&self, address: &str) -> Vec<DeviceAction> {
        match self.device(address) {
            Some(d) if d.paired && d.connected => vec![DeviceAction::Disconnect, DeviceAction::Forget],
            Some(d) if d.paired => vec![DeviceAction::Connect, DeviceAction::Forget],
            Some(_) => vec![DeviceAction::Pair],
            None => Vec::new(),
        }
    }

    /// Focus on a row that can be chosen: headers are skipped (the nearest one at or after `from`, else before).
    fn selectable(rows: &[Row], from: usize) -> usize {
        let is_item = |r: &Row| !matches!(r, Row::Header(_));
        let from = from.min(rows.len().saturating_sub(1));
        rows.iter().enumerate().skip(from).find(|(_, r)| is_item(r)).map(|(i, _)| i)
            .or_else(|| rows.iter().enumerate().take(from + 1).rev().find(|(_, r)| is_item(r)).map(|(i, _)| i))
            .unwrap_or(0)
    }
}

impl Core {
    pub fn bt(&self) -> &BtState {
        &self.bt
    }

    pub(super) fn bt_open(&self) -> bool {
        self.bt.open
    }

    pub(super) fn bt_prompt_open(&self) -> bool {
        self.bt.prompt.as_ref().is_some_and(|p| !p.answered)
    }

    /// Settings > Bluetooth: opens the list and asks for a fresh read.
    pub(super) fn open_bluetooth(&mut self) -> Vec<Request> {
        self.bt.open = true;
        self.bt.view = View::List;
        self.bt.focus = BtState::selectable(&self.bt.rows(), 0);
        self.bt.failed = None;
        vec![Request::BtRefresh]
    }

    /// Closes the Bluetooth screens without moving the focus (the overlay closes them).
    pub(super) fn close_bluetooth_screens(&mut self) { self.bt.open = false; self.bt.view = View::List; }

    fn close_bluetooth(&mut self) {
        self.bt.open = false;
        self.bt.view = View::List;
        self.focus = Focus::Item(4);
    }

    /// Clamps the focus to what the current view has (a list row that exists and is not a header).
    fn clamp_bt(&mut self) {
        match self.bt.view.clone() {
            View::List => {
                let rows = self.bt.rows();
                self.bt.focus = if rows.is_empty() { 0 } else { BtState::selectable(&rows, self.bt.focus) };
            }
            View::Detail(address) => {
                let n = self.bt.actions(&address).len();
                self.bt.focus = self.bt.focus.min(n.saturating_sub(1));
            }
            View::ConfirmForget(_) => self.bt.focus = self.bt.focus.min(1),
        }
    }

    /// Intents on the Bluetooth screens (the prompt takes the controls before this).
    pub(super) fn apply_bt_screen(&mut self, action: Action) -> Vec<Request> {
        match self.bt.view.clone() {
            View::List => self.apply_bt_list(action),
            View::Detail(address) => self.apply_bt_detail(&address, action),
            View::ConfirmForget(address) => self.apply_bt_confirm(&address, action),
        }
    }

    fn apply_bt_list(&mut self, action: Action) -> Vec<Request> {
        let rows = self.bt.rows();
        let f = self.bt.focus;
        match action {
            Action::Back => self.close_bluetooth(),
            Action::Up | Action::Down if !rows.is_empty() => {
                let next = if action == Action::Up { f.saturating_sub(1) } else { (f + 1).min(rows.len() - 1) };
                self.bt.focus = BtState::selectable(&rows, next);
            }
            Action::Accept => match rows.get(f) {
                Some(Row::Device(i)) => {
                    let address = self.bt.snapshot.devices[*i].address.clone();
                    self.bt.view = View::Detail(address);
                    self.bt.focus = 0;
                    self.bt.failed = None;
                }
                Some(Row::Search) => {
                    let on = !self.bt.snapshot.discovering;
                    return vec![Request::BtScan(on)];
                }
                Some(Row::ShowUnnamed) => {
                    self.bt.show_unnamed = !self.bt.show_unnamed;
                    self.clamp_bt();
                }
                _ => {}
            },
            _ => {}
        }
        Vec::new()
    }

    fn apply_bt_detail(&mut self, address: &str, action: Action) -> Vec<Request> {
        let actions = self.bt.actions(address);
        let n = actions.len();
        match action {
            Action::Back => {
                self.bt.view = View::List;
                self.bt.focus = 0;
                self.clamp_bt();
            }
            Action::Up => self.bt.focus = self.bt.focus.saturating_sub(1),
            Action::Down => self.bt.focus = (self.bt.focus + 1).min(n.saturating_sub(1)),
            Action::Accept if self.bt.busy.is_none() => {
                let Some(&chosen) = actions.get(self.bt.focus) else { return Vec::new() };
                let address = address.to_string();
                let (op, request) = match chosen {
                    DeviceAction::Forget => {
                        self.bt.view = View::ConfirmForget(address);
                        self.bt.focus = 1;
                        return Vec::new();
                    }
                    DeviceAction::Connect => (BtOp::Connect, Request::BtConnect { address: address.clone() }),
                    DeviceAction::Disconnect => (BtOp::Disconnect, Request::BtDisconnect { address: address.clone() }),
                    DeviceAction::Pair => (BtOp::Pair, Request::BtPair { address: address.clone() }),
                };
                self.bt.busy = Some((address, op));
                self.bt.failed = None;
                return vec![request];
            }
            _ => {}
        }
        Vec::new()
    }

    fn apply_bt_confirm(&mut self, address: &str, action: Action) -> Vec<Request> {
        match action {
            Action::Back => return self.apply_bt_forget_answer(address, false),
            Action::Left | Action::Up => self.bt.focus = 0,
            Action::Right | Action::Down => self.bt.focus = 1,
            Action::Accept => return self.apply_bt_forget_answer(address, self.bt.focus == 0),
            _ => {}
        }
        Vec::new()
    }

    /// Yes forgets the device (the result comes back as `BtOpResult`); no, or B, goes back to its screen.
    fn apply_bt_forget_answer(&mut self, address: &str, yes: bool) -> Vec<Request> {
        if !yes {
            self.bt.view = View::Detail(address.to_string());
            self.bt.focus = 0;
            return Vec::new();
        }
        self.bt.view = View::Detail(address.to_string());
        self.bt.focus = 0;
        if self.bt.busy.is_some() {
            return Vec::new();
        }
        self.bt.busy = Some((address.to_string(), BtOp::Forget));
        vec![Request::BtForget { address: address.to_string() }]
    }

    /// The passkey or confirmation takes the controls. A confirmation: A yes, B no. A typed code: A done, B rejects.
    /// A passkey shown for typing on the device: B cancels the pairing.
    pub(super) fn apply_bt_prompt(&mut self, action: Action) -> Vec<Request> {
        let Some(prompt) = self.bt.prompt.as_mut() else { return Vec::new() };
        if prompt.answered {
            return Vec::new();
        }
        let address = prompt.address.clone();
        let reply = match (prompt.kind, action) {
            (PromptKind::Confirm | PromptKind::Type, Action::Accept) => Some(Request::BtReply { accept: true }),
            (PromptKind::Confirm | PromptKind::Type, Action::Back) => Some(Request::BtReply { accept: false }),
            (PromptKind::Show, Action::Back) => Some(Request::BtCancelPair { address }),
            _ => None,
        };
        if reply.is_some() {
            prompt.answered = true;
        }
        reply.into_iter().collect()
    }

    /// Results of the owner: the snapshot, the prompt, the end of an operation and the connection transitions.
    pub(super) fn apply_bt_event(&mut self, event: Event) -> Vec<Request> {
        match event {
            Event::Bluetooth(snapshot) => {
                self.bt.snapshot = snapshot;
                let gone = match self.bt.view.clone() {
                    View::Detail(a) | View::ConfirmForget(a) => self.bt.device(&a).is_none(),
                    View::List => false,
                };
                if gone {
                    self.bt.view = View::List;
                }
                self.clamp_bt();
            }
            Event::BtPrompt { address, code, kind } => {
                self.bt.prompt = Some(Prompt { address, code, kind, answered: false });
            }
            Event::BtOpResult { address, op, ok } => {
                self.bt.busy = None;
                self.bt.prompt = None;
                // A controller the policy paired shows no failure on the device screen (autopair.rs).
                if !self.autopad_result(&address, op) {
                    if ok {
                        self.bt.failed = None;
                        if op == BtOp::Forget && self.bt.view == View::Detail(address.clone()) {
                            self.bt.view = View::List;
                        }
                    } else {
                        self.bt.failed = Some((address, op));
                    }
                }
                self.clamp_bt();
            }
            Event::BtConnection { address, name, kind, connected } => {
                self.bt.transition = Some(Transition { address: address.clone(), name, kind, connected });
                // An audio device that connects should become the output. Placeholder: item 15 (audio.rs) takes it.
                if connected && kind == DeviceKind::Audio {
                    return vec![Request::PreferAudioSink { address }];
                }
            }
            _ => {}
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests;
