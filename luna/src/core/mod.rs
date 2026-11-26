//! Core: UI state, screens and intents. Pure: no I/O, no slint, no Command, no D-Bus.
//! Effect requests leave as `Request`; effect results come back as `Event`. `main.rs` wires the owners.
//!
//! One file per domain: `nav` (tabs, focus, dispatch), `hosts` (Home), `settings`, `power`, `overlay`.
//! `types` holds what crosses the boundary. This file only composes: the state and its constructor.

mod hosts;
mod nav;
mod overlay;
mod power;
mod settings;
mod types;

pub use hosts::{AppsState, APP_COLUMNS};
pub use types::{Action, App, AppsError, Event, Focus, Host, Request};

use types::Tab;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Core {
    tab: Tab,
    focus: Focus,
    lang: String,
    text_scale: u32,
    // Stream and overlay state: there is no stream yet (slice 10); the overlay only opens while one runs.
    stream_running: bool,
    overlay_open: bool,
    pads: usize,
    hosts: Vec<Host>,
    /// Address of the host whose apps are shown.
    selected: Option<String>,
    apps: Vec<App>,
    apps_state: AppsState,
}

impl Core {
    pub fn new(lang: &str, text_scale: u32) -> Core {
        let (lang, text_scale) = settings::initial(lang, text_scale);
        Core {
            tab: Tab::Home,
            // No host is known yet, so Home has no item and the focus starts on the tab bar.
            focus: Focus::Tabs,
            lang,
            text_scale,
            stream_running: false,
            overlay_open: false,
            pads: 0,
            hosts: Vec::new(),
            selected: None,
            apps: Vec::new(),
            apps_state: AppsState::Idle,
        }
    }
}
