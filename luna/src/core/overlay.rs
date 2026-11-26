//! Overlay during a stream (Select+Start held 2 s). Holds the stream flag, the overlay state and the number of
//! connected gamepads. The bridge forwards `overlay_armed` to input.

use super::Core;

impl Core {
    /// Connected gamepads (hotplug). No effect on screen yet.
    #[allow(dead_code)] // read by the overlay screen (slice 16)
    pub fn pads(&self) -> usize {
        self.pads
    }

    pub fn set_pads(&mut self, n: usize) {
        self.pads = n;
    }

    /// The overlay can only be requested while a stream runs. The bridge forwards this to input.
    pub fn overlay_armed(&self) -> bool {
        self.stream_running
    }

    #[allow(dead_code)] // the stream (slice 10) toggles this
    pub fn set_stream_running(&mut self, on: bool) {
        self.stream_running = on;
        if !on {
            self.overlay_open = false;
        }
    }

    #[allow(dead_code)] // read by the overlay screen (slice 16)
    pub fn overlay_open(&self) -> bool {
        self.overlay_open
    }

    /// Select+Start held: does nothing without a running stream.
    pub fn overlay_requested(&mut self) -> Vec<super::types::Request> {
        if self.stream_running {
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
        c.set_stream_running(true);
        assert!(c.overlay_armed());
        c.overlay_requested();
        assert!(c.overlay_open());
        c.set_stream_running(false);
        assert!(!c.overlay_open(), "stopping the stream closes the overlay");
    }

    #[test]
    fn connected_pads_are_stored() {
        let mut c = Core::new("pt_BR", 100);
        assert_eq!(c.pads(), 0);
        c.set_pads(2);
        assert_eq!(c.pads(), 2);
    }
}
