//! The X11 side of the stream hint's window (item 53): the window is override-redirect (set by the winit hook in
//! `ui_bridge/mod.rs`), so the window manager leaves its stacking alone; the fullscreen Moonlight window can still be
//! restacked above it, so the bridge raises it again every 500 ms while the hint is on. Raising takes no focus. No
//! slint in here: the window id comes from the bridge.

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConfigureWindowAux, ConnectionExt, StackMode};
use x11rb::rust_connection::RustConnection;

/// A connection to the display Luna runs on (`DISPLAY`), used only to raise the hint window.
pub struct Stacking {
    conn: RustConnection,
}

impl Stacking {
    /// Connects to `DISPLAY`. None when there is no X server (then the hint is not raised).
    pub fn connect() -> Option<Stacking> {
        x11rb::connect(None).ok().map(|(conn, _screen)| Stacking { conn })
    }

    /// Puts `window` at the top of the stacking order. True when the request went out.
    pub fn raise(&self, window: u32) -> bool {
        let aux = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
        self.conn.configure_window(window, &aux).is_ok() && self.conn.flush().is_ok()
    }
}
