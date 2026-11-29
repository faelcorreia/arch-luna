//! Overlay during a stream (Select+Start held 2 s, `OverlayRequested`): the Luna window comes up over Moonlight with
//! a menu (Back to game, Audio, Display, Bluetooth, End stream, Quit game on the PC, Power off). This file holds the
//! menu's items and state, the connected gamepads, and the overlay flag; the routing of the controls is in `nav.rs`
//! (it also drives the Audio, Display and Bluetooth screens opened from the menu). The stream flag lives in
//! `stream.rs` (`playing`); the bridge forwards `overlay_armed` to input and shows or hides the window. Tests in
//! `core/overlay/tests.rs`.

use super::types::Request;
use super::Core;

/// The menu, top to bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItem {
    /// Closes the overlay: the stream is back in front, Moonlight has the controls.
    Back,
    Audio,
    Display,
    Bluetooth,
    /// SIGTERM to the local `moonlight stream`; the game keeps running on the PC.
    EndStream,
    /// End the stream, then `moonlight quit <host>`.
    QuitGame,
    /// The power-off intent (the same as the Power tab).
    PowerOff,
}

impl MenuItem {
    pub const ALL: [MenuItem; 7] = [
        MenuItem::Back,
        MenuItem::Audio,
        MenuItem::Display,
        MenuItem::Bluetooth,
        MenuItem::EndStream,
        MenuItem::QuitGame,
        MenuItem::PowerOff,
    ];
}

impl Core {
    /// Connected gamepads (hotplug). The auto-pairing policy reads the count itself; this is for the tests.
    #[allow(dead_code)] // read by the tests of the auto-pairing policy
    pub fn pads(&self) -> usize {
        self.pads
    }

    /// The gamepads connected now (from the input layer). A change may stop or resume the auto search.
    pub fn set_pads(&mut self, n: usize) -> Vec<Request> {
        self.pads = n;
        self.autopad_sync()
    }

    /// The overlay can only be requested while a stream runs. The bridge forwards this to input.
    pub fn overlay_armed(&self) -> bool {
        self.playing.is_some()
    }

    /// The overlay is up (the Luna window is over Moonlight).
    pub fn overlay_open(&self) -> bool {
        self.overlay_open
    }

    /// The focus in the overlay menu: an index into `MenuItem::ALL`.
    pub fn overlay_focus(&self) -> usize {
        self.overlay_focus
    }

    /// The Luna window is hidden (minimized, so Moonlight has the screen) while a stream runs and the overlay is down.
    pub fn luna_hidden(&self) -> bool {
        self.playing.is_some() && !self.overlay_open
    }

    /// Select+Start held: opens the overlay while a stream runs (on the menu's first item), and does nothing otherwise.
    pub fn overlay_requested(&mut self) -> Vec<Request> {
        if self.playing.is_some() && !self.overlay_open {
            self.overlay_open = true;
            self.overlay_focus = 0;
            self.hint.cancel(); // the menu covers the hint; it does not come back after it
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests;
