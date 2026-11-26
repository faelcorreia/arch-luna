//! Overlay during a stream (Select+Start held 2 s). Holds the overlay state and the number of connected
//! gamepads. The stream flag lives in `stream.rs` (`playing`); the bridge forwards `overlay_armed` to input.

use super::types::Request;
use super::Core;

impl Core {
    /// Connected gamepads (hotplug). No effect on screen yet.
    #[allow(dead_code)] // read by the overlay screen (slice 16)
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

    #[allow(dead_code)] // read by the overlay screen (slice 16)
    pub fn overlay_open(&self) -> bool {
        self.overlay_open
    }

    /// Select+Start held: does nothing without a running stream.
    pub fn overlay_requested(&mut self) -> Vec<super::types::Request> {
        if self.playing.is_some() {
            self.overlay_open = true;
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_only_opens_with_stream_running() {
        let mut c = Core::new("pt_BR", 100);
        assert!(!c.overlay_armed());
        c.overlay_requested();
        assert!(!c.overlay_open(), "without a stream the request is ignored");
        c.playing = Some("Desktop".into());
        assert!(c.overlay_armed());
        c.overlay_requested();
        assert!(c.overlay_open());
    }

    #[test]
    fn connected_pads_are_stored() {
        let mut c = Core::new("pt_BR", 100);
        assert_eq!(c.pads(), 0);
        c.set_pads(2);
        assert_eq!(c.pads(), 2);
    }
}
