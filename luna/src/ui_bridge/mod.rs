//! Drawing bridge: the only module that imports slint. Draws the core state and turns screen and input
//! events into intents. No system I/O and no business rules. One file per screen: `home`, `settings`, `power`;
//! this file holds the shell (window, tab bar and focus), the input wiring and the language switch.

mod home;
mod power;
mod settings;

use crate::core::{Action, Core, Event, Focus, Request};
use crate::input::{InputEvent, Link};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

slint::include_modules!();

/// Shared bridge state: the core, requests to effect owners, and what was last sent to input.
struct Bridge {
    core: RefCell<Core>,
    sink: RefCell<Box<dyn FnMut(Request)>>,
    applied_lang: RefCell<String>,
    armed_tx: Sender<bool>,
    armed_sent: Cell<bool>,
}

impl Bridge {
    /// Applies an intent (from the screen, the gamepad or an effect), sends the requests, and redraws.
    fn update(&self, w: &MainWindow, f: impl FnOnce(&mut Core) -> Vec<Request>) {
        let requests = f(&mut self.core.borrow_mut());
        for req in requests {
            (self.sink.borrow_mut())(req);
        }
        self.sync(w);
    }

    /// Mirrors the core on screen and tells input if the overlay arm state changed.
    fn sync(&self, w: &MainWindow) {
        let core = self.core.borrow();
        draw(w, &core, &self.applied_lang);
        let armed = core.overlay_armed();
        if armed != self.armed_sent.get() {
            self.armed_sent.set(armed);
            let _ = self.armed_tx.send(armed);
        }
    }
}

/// Runs the window until it closes. `renderer` is `auto|femtovg|software` (`auto` lets Slint choose).
/// Gamepad events arrive through `link` and owner events through `events`; a timer drains both on the UI
/// thread, like the keyboard.
pub fn run(
    core: Core,
    renderer: &str,
    sink: impl FnMut(Request) + 'static,
    link: Link,
    events: Receiver<Event>,
) -> Result<(), slint::PlatformError> {
    if renderer != "auto" {
        slint::BackendSelector::new().renderer_name(renderer.to_string()).select()?;
    }
    let window = MainWindow::new()?;
    window.window().set_fullscreen(true);

    let bridge = Rc::new(Bridge {
        core: RefCell::new(core),
        sink: RefCell::new(Box::new(sink)),
        applied_lang: RefCell::new(String::new()),
        armed_tx: link.armed,
        armed_sent: Cell::new(false),
    });
    bridge.sync(&window);

    let weak = window.as_weak();
    {
        let bridge = bridge.clone();
        let weak = weak.clone();
        window.on_action(move |code| {
            let (Some(action), Some(w)) = (Action::from_code(code), weak.upgrade()) else { return };
            bridge.update(&w, |c| c.apply(action));
        });
    }

    // Gamepad (gilrs) events arrive on a channel; the timer drains them on the UI thread, like the keyboard.
    let rx = link.rx;
    let poll = slint::Timer::default();
    {
        let bridge = bridge.clone();
        poll.start(slint::TimerMode::Repeated, Duration::from_millis(10), move || {
            let Some(w) = weak.upgrade() else { return };
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    InputEvent::Action(a) => bridge.update(&w, |c| c.apply(a)),
                    InputEvent::OverlayRequested => bridge.update(&w, |c| c.overlay_requested()),
                    InputEvent::Pads(n) => bridge.update(&w, |c| {
                        c.set_pads(n);
                        Vec::new()
                    }),
                }
            }
            while let Ok(ev) = events.try_recv() {
                bridge.update(&w, |c| c.apply_event(ev));
            }
        });
    }

    window.run()
}

/// Mirrors the core state into Slint properties: the shell first, then each screen, then the language.
fn draw(w: &MainWindow, core: &Core, applied_lang: &RefCell<String>) {
    w.set_tab_index(core.tab().index());
    // -1 is the tab bar; the items of the screen are 0..n.
    w.set_focus_index(match core.focus() {
        Focus::Tabs => -1,
        Focus::Item(i) => i as i32,
    });
    home::draw(w, core);
    settings::draw(w, core);
    power::draw(w, core);

    // Switches the language live when it changes.
    let lang = settings::lang_code(core);
    if *applied_lang.borrow() != lang {
        if let Err(e) = slint::select_bundled_translation(lang) {
            eprintln!("luna: language {lang}: {e}");
        }
        *applied_lang.borrow_mut() = lang.to_string();
    }
}
