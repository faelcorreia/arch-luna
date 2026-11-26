//! Drawing bridge: the only module that imports slint. Draws the core state and turns screen and input
//! events into intents. No system I/O and no business rules.

use crate::core::{Action, AppsState, Core, Event, Focus, Request, APP_COLUMNS};
use crate::input::{InputEvent, Link};
use slint::{ModelRc, VecModel};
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
            while let Ok(ev) = events.try_recv() {
                bridge.update(&w, |c| c.apply_event(ev));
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
    // -1 is the tab bar; the items of the screen are 0..n.
    w.set_foco(match core.focus() {
        Focus::Tabs => -1,
        Focus::Item(i) => i as i32,
    });
    w.set_idioma(lang.into());
    w.set_escala_pct(core.text_scale() as i32);
    w.global::<Theme>().set_escala(core.text_scale() as f32 / 100.0);
    w.set_hosts(ModelRc::new(VecModel::from(
        core.hosts()
            .iter()
            .map(|h| HostItem {
                name: h.name.as_str().into(),
                online: h.online,
                paired: h.paired,
                chosen: core.selected() == Some(h.address.as_str()),
            })
            .collect::<Vec<_>>(),
    )));
    w.set_apps(ModelRc::new(VecModel::from(
        core.apps()
            .iter()
            .enumerate()
            .map(|(k, a)| AppItem {
                name: a.name.as_str().into(),
                row: (k / APP_COLUMNS) as i32,
                col: (k % APP_COLUMNS) as i32,
            })
            .collect::<Vec<_>>(),
    )));
    w.set_apps_state(match core.apps_state() {
        AppsState::Idle => 0,
        AppsState::Loading => 1,
        AppsState::Ready => 2,
        AppsState::Unreachable => 3,
        AppsState::Failed => 4,
    });
    if *applied_lang.borrow() != lang {
        if let Err(e) = slint::select_bundled_translation(lang) {
            eprintln!("luna: language {lang}: {e}");
        }
        *applied_lang.borrow_mut() = lang.to_string();
    }
}
