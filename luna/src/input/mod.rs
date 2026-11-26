//! Input: the gamepad (gilrs) becomes core actions; Select+Start held becomes `OverlayRequested`.
//! Runs on its own thread and touches neither slint nor adapters. The receiver is `ui_bridge/mod.rs`.
//! The keyboard does not pass through here: Slint already sends the same actions through the bridge.

pub mod hold;
pub mod pad;
pub mod repeat;

use crate::core::Action;
use gilrs::{Axis, Button, EventType, GamepadId, Gilrs, GilrsBuilder, PowerInfo};
use hold::{OverlayHold, Pressed};
use repeat::Repeat;
use std::collections::HashSet;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

/// What input sends to the bridge (and from there to the core).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputEvent {
    Action(Action),
    OverlayRequested,
    /// How many gamepads are connected right now (hotplug).
    Pads(usize),
    /// A gamepad connected or disconnected: its name, and its charge in percent when the pad reports one (toasts).
    Pad { connected: bool, name: String, battery: Option<u8> },
}

/// Ends of the input thread: events to the bridge, and the overlay arm/disarm switch (driven by core state).
pub struct Link {
    pub rx: Receiver<InputEvent>,
    pub armed: Sender<bool>,
}

/// Starts the input thread. `hold_ms` comes from the config (`overlay_hold_ms`).
pub fn spawn(hold_ms: u64) -> Link {
    let (ev_tx, ev_rx) = mpsc::channel();
    let (armed_tx, armed_rx) = mpsc::channel();
    let spawned = thread::Builder::new()
        .name("luna-input".into())
        .spawn(move || run(hold_ms, ev_tx, armed_rx));
    if let Err(e) = spawned {
        eprintln!("luna: input thread: {e}");
    }
    Link { rx: ev_rx, armed: armed_tx }
}

const TICK: Duration = Duration::from_millis(8);

fn run(hold_ms: u64, out: Sender<InputEvent>, armed_rx: Receiver<bool>) {
    let mut gilrs = match GilrsBuilder::new()
        .with_default_filters(true)
        .add_env_mappings(true) // SDL_GAMECONTROLLERCONFIG
        .add_included_mappings(true) // SDL mappings bundled with gilrs
        .build()
    {
        Ok(g) => g,
        Err(e) => {
            eprintln!("luna: gamepad unavailable: {e}");
            return;
        }
    };

    let started = Instant::now();
    let mut pressed: HashSet<Button> = HashSet::new();
    let mut repeat = Repeat::default();
    let mut hold = OverlayHold::new(hold_ms);
    let (mut stick_x, mut stick_y) = (0.0f32, 0.0f32);
    let mut stick_dir = None;

    let send = |ev: InputEvent| out.send(ev).is_ok();

    loop {
        let now = started.elapsed().as_millis() as u64;

        loop {
            match armed_rx.try_recv() {
                Ok(on) => {
                    hold.set_armed(on);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }

        while let Some(ev) = gilrs.next_event() {
            match ev.event {
                EventType::ButtonPressed(b, _) => {
                    pressed.insert(b);
                    if let Some(a) = pad::button_action(b) {
                        let out_action = if pad::is_direction(a) { repeat.press(a, now) } else { Some(a) };
                        if let Some(a) = out_action {
                            if !send(InputEvent::Action(a)) {
                                return;
                            }
                        }
                    }
                }
                EventType::ButtonReleased(b, _) => {
                    pressed.remove(&b);
                    if let Some(a) = pad::button_action(b) {
                        if pad::is_direction(a) {
                            repeat.release(a);
                        }
                    }
                }
                EventType::AxisChanged(axis, v, _) => {
                    match axis {
                        Axis::LeftStickX => stick_x = v,
                        Axis::LeftStickY => stick_y = v,
                        _ => continue,
                    }
                    let dir = pad::stick_dir(stick_x, stick_y);
                    if dir != stick_dir {
                        if let Some(old) = stick_dir {
                            repeat.release(old);
                        }
                        stick_dir = dir;
                        if let Some(a) = dir.and_then(|a| repeat.press(a, now)) {
                            if !send(InputEvent::Action(a)) {
                                return;
                            }
                        }
                    }
                }
                EventType::Connected => {
                    if !pad_changed(&gilrs, ev.id, true, &out) {
                        return;
                    }
                }
                EventType::Disconnected => {
                    if !pad_changed(&gilrs, ev.id, false, &out) {
                        return;
                    }
                }
                _ => {}
            }
        }

        let combo = Pressed {
            select: pressed.contains(&Button::Select),
            start: pressed.contains(&Button::Start),
            other: pressed.iter().any(|b| !matches!(b, Button::Select | Button::Start)),
        };
        if hold.update(now, combo) && !send(InputEvent::OverlayRequested) {
            return;
        }
        if let Some(a) = repeat.tick(now) {
            if !send(InputEvent::Action(a)) {
                return;
            }
        }

        thread::sleep(TICK);
    }
}

/// Sends the gamepad count and the change (name, charge). False when the bridge is gone.
fn pad_changed(gilrs: &Gilrs, id: GamepadId, connected: bool, out: &Sender<InputEvent>) -> bool {
    let n = gilrs.gamepads().filter(|(_, g)| g.is_connected()).count();
    let pad = gilrs.gamepad(id);
    let battery = match pad.power_info() {
        PowerInfo::Discharging(p) | PowerInfo::Charging(p) => Some(p),
        _ => None,
    };
    let name = pad.name().to_string();
    out.send(InputEvent::Pads(n)).is_ok() && out.send(InputEvent::Pad { connected, name, battery }).is_ok()
}
