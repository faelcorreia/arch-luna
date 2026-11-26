//! Drawing bridge: the only module that imports slint. Draws the core state and turns screen and input
//! events into intents. No system I/O and no business rules.

use crate::core::{Action, Core, Request};
use crate::input::{InputEvent, Link};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc::Sender;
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
    /// Applies an intent (from the screen or the gamepad), sends the requests, and redraws.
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
/// Gamepad events arrive through `link` and are drained by a timer on the UI thread.
pub fn run(
    core: Core,
    renderer: &str,
    sink: impl FnMut(Request) + 'static,
    link: Link,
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
        window.on_acao(move |code| {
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
        });
    }

    window.run()
}

/// Mirrors the core state into Slint properties. Switches the language live when it changes.
fn draw(w: &MainWindow, core: &Core, applied_lang: &RefCell<String>) {
    // Language not set shows English (the source text of the .slint files).
    let lang = if core.lang().is_empty() { "en" } else { core.lang() };
    w.set_aba(core.tab().index());
    w.set_foco(core.focus() as i32);
    w.set_idioma(lang.into());
    w.set_escala_pct(core.text_scale() as i32);
    w.global::<Theme>().set_escala(core.text_scale() as f32 / 100.0);
    if *applied_lang.borrow() != lang {
        if let Err(e) = slint::select_bundled_translation(lang) {
            eprintln!("luna: language {lang}: {e}");
        }
        *applied_lang.borrow_mut() = lang.to_string();
    }
}
