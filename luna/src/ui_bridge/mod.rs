//! Drawing bridge: the only module that imports slint. Draws the core state and turns screen and input
//! events into intents. No system I/O and no business rules. One file per screen: `home`, `settings`, `power`,
//! `pair`, `network` (header icon and the Wi-Fi screen), `netconf`, `bluetooth` (the Bluetooth list, device and prompt),
//! `audio` and `display`, and `toast` (the toasts over Home and the other tabs). This file holds the shell (window,
//! tab bar and focus), the virtual keyboard (shared by the text fields; it mirrors `Core::keyboard`), the input wiring,
//! the language switch and the window itself (minimized while a stream runs).

mod audio;
mod bluetooth;
mod boot;
mod confirm;
mod display;
mod emblem;
mod home;
mod netconf;
mod network;
mod overlay;
mod pair;
mod power;
mod save;
mod settings;
mod system;
mod toast;
mod x11;
#[cfg(test)]
mod keyboard_tests;

use crate::core::{Action, Core, Event, Focus, Key, KeyKind, Keyboard, Mode, NetField, Purpose, Request};
use crate::input::{InputEvent, Link};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender};
use slint::{ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};
use slint::winit_030::winit::{self, platform::x11::{WindowAttributesExtX11, WindowType}};
use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::winit_030::WinitWindowAccessor;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Set while the stream hint's window is created (`HintWindow::new`, where Slint runs the hook): winit makes that window
/// override-redirect, so the window manager does not manage it, does not focus it and does not stack it under the
/// fullscreen Moonlight (item 53).
static HINT_NEXT_WINDOW: AtomicBool = AtomicBool::new(false);

/// The winit hook (`BackendSelector`): only the stream hint's window gets the attributes; the others pass through.
fn window_hook(attributes: winit::window::WindowAttributes) -> winit::window::WindowAttributes {
    if HINT_NEXT_WINDOW.load(Ordering::SeqCst) {
        attributes.with_override_redirect(true).with_x11_window_type(vec![WindowType::Notification])
    } else {
        attributes
    }
}

slint::include_modules!();

/// The stream hint's window (`ui/hint.slint`, compiled apart by `build.rs` into OUT_DIR/hint.rs; item 53).
mod hint_window {
    include!(concat!(env!("OUT_DIR"), "/hint.rs"));
}
use hint_window::HintWindow;

/// Shared bridge state: the core, requests to effect owners, and what was last sent to input.
struct Bridge {
    core: RefCell<Core>,
    sink: RefCell<Box<dyn FnMut(Request)>>,
    applied_lang: RefCell<String>,
    armed_tx: Sender<bool>,
    armed_sent: Cell<bool>,
    /// The window is minimized: a stream runs and the overlay is down (Moonlight has the screen).
    minimized: Cell<bool>,
    /// The toasts last drawn: the model is replaced only when they change (the entry animation runs once).
    toasts_drawn: RefCell<Vec<crate::core::Toast>>,
    /// The emblem at the top, resized to its physical size (`emblem.rs`).
    emblem: RefCell<emblem::Emblem>,
    /// The stream hint over Moonlight (item 53): its window, and whether it is on (shown or hidden on a change only).
    hint: HintWindow,
    hint_shown: Cell<bool>,
    /// The X connection that raises the hint (None without X), and when it was last raised (the core's clock).
    stacking: Option<x11::Stacking>,
    raised_at: Cell<Option<Duration>>,
}

/// The X window id of the stream hint's window, once it exists (`x11.rs` raises it by this id).
fn hint_window_id(hint: &HintWindow) -> Option<u32> {
    hint.window()
        .with_winit_window(|w| match w.window_handle().ok()?.as_raw() {
            RawWindowHandle::Xlib(h) => Some(h.window as u32),
            RawWindowHandle::Xcb(h) => Some(h.window.get()),
            _ => None,
        })
        .flatten()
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

    /// Mirrors the core on screen, tells input if the overlay arm state changed, and minimizes the window while a
    /// stream runs with the overlay down (Moonlight has the screen). Opening the overlay restores it on top.
    fn sync(&self, w: &MainWindow) {
        let core = self.core.borrow();
        draw(w, &core, &self.applied_lang);
        toast::draw(w, &core, &self.toasts_drawn);
        draw_emblem(w, &self.emblem);
        let armed = core.overlay_armed();
        if armed != self.armed_sent.get() {
            self.armed_sent.set(armed);
            let _ = self.armed_tx.send(armed);
        }
        let hidden = core.luna_hidden();
        if hidden != self.minimized.get() {
            self.minimized.set(hidden);
            // Minimized, not unmapped: on X11 a window that was unmapped came back at its old size while the
            // fullscreen flag stayed on, and a minimized one keeps both.
            w.window().set_minimized(hidden);
        }
        let hint = core.stream_hint_shown();
        if hint != self.hint_shown.get() {
            self.hint_shown.set(hint);
            if hint {
                show_hint(&self.hint, w);
            } else if let Err(e) = self.hint.hide() {
                eprintln!("luna: stream hint: {e}");
            }
        }
    }
}

/// Runs the window until it closes. `renderer` is `auto|femtovg|software` (`auto` lets Slint choose).
/// Gamepad events arrive through `link` and owner events through `events`; a timer drains both on the UI
/// thread, like the keyboard. The loop runs until quit, not until the last window closes, so it keeps going
/// while the window is minimized for a stream.
pub fn run(
    core: Core,
    renderer: &str,
    sink: impl FnMut(Request) + 'static,
    link: Link,
    events: Vec<Receiver<Event>>,
    debug_overlay: Option<Duration>,
) -> Result<(), slint::PlatformError> {
    let mut selector = slint::BackendSelector::new().with_winit_window_attributes_hook(window_hook);
    if renderer != "auto" {
        selector = selector.renderer_name(renderer.to_string());
    }
    selector.select()?;
    // The hint's window is made override-redirect by the hook, at its creation (item 53).
    HINT_NEXT_WINDOW.store(true, Ordering::SeqCst);
    let hint = HintWindow::new();
    HINT_NEXT_WINDOW.store(false, Ordering::SeqCst);
    let hint = hint?;
    let window = MainWindow::new()?;
    // The selector's native names, in `config::LANGS` order (item 26).
    let names: Vec<slint::SharedString> = crate::config::LANG_NAMES.iter().map(|n| (*n).into()).collect();
    window.set_lang_names(ModelRc::new(VecModel::from(names)));
    window.window().set_fullscreen(true);
    window.window().on_close_requested(|| {
        let _ = slint::quit_event_loop();
        slint::CloseRequestResponse::HideWindow
    });

    let bridge = Rc::new(Bridge {
        core: RefCell::new(core),
        sink: RefCell::new(Box::new(sink)),
        applied_lang: RefCell::new(String::new()),
        armed_tx: link.armed,
        armed_sent: Cell::new(false),
        minimized: Cell::new(false),
        toasts_drawn: RefCell::new(Vec::new()),
        emblem: RefCell::new(emblem::Emblem::new()),
        hint,
        hint_shown: Cell::new(false),
        stacking: x11::Stacking::connect(),
        raised_at: Cell::new(None),
    });
    bridge.sync(&window);

    let weak = window.as_weak();
    {
        let bridge = bridge.clone();
        let weak = weak.clone();
        // Printable text from the physical keyboard goes to the open keyboard (the core ignores it otherwise).
        window.on_typed(move |text| {
            let Some(w) = weak.upgrade() else { return };
            bridge.update(&w, |c| {
                c.type_text(&text);
                Vec::new()
            });
        });
    }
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
    let started = std::time::Instant::now();
    let poll = slint::Timer::default();
    {
        let bridge = bridge.clone();
        // Test hook (`LUNA_DEBUG_OVERLAY`, ARCH.md): the overlay opens once, that long after a stream starts.
        let mut stream_began: Option<Duration> = None;
        let mut hook_done = false;
        poll.start(slint::TimerMode::Repeated, Duration::from_millis(10), move || {
            let Some(w) = weak.upgrade() else { return };
            // The core's clock for the retries and the toasts (no effect; read by the policy and the queue only).
            bridge.core.borrow_mut().set_clock(started.elapsed());
            // The emblem follows the window's scale factor, which can change without any core event (cheap when not).
            draw_emblem(&w, &bridge.emblem);
            // While the hint is on, it is raised again every 500 ms: openbox restacks the fullscreen game above it.
            if bridge.hint_shown.get() {
                let now = started.elapsed();
                let due = bridge.raised_at.get().is_none_or(|at| now >= at + Duration::from_millis(500));
                if due {
                    bridge.raised_at.set(Some(now));
                    if let (Some(stacking), Some(id)) = (&bridge.stacking, hint_window_id(&bridge.hint)) {
                        stacking.raise(id);
                    }
                }
            }
            let expired = {
                let mut core = bridge.core.borrow_mut();
                let toasts = core.expire_toasts();
                core.expire_stream_hint() || toasts
            };
            if expired {
                bridge.update(&w, |_| Vec::new());
            }
            // The autosave (item 18): due after its debounce, one save at a time. Empty most of the time.
            let saves = bridge.core.borrow_mut().vault_tick();
            if !saves.is_empty() {
                bridge.update(&w, |_| saves);
            }
            if let Some(after) = debug_overlay.filter(|_| !hook_done) {
                if bridge.core.borrow().playing().is_some() {
                    let began = *stream_began.get_or_insert(started.elapsed());
                    if started.elapsed() >= began + after {
                        hook_done = true;
                        bridge.update(&w, |c| c.overlay_requested());
                    }
                }
            }
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    InputEvent::Action(a) => bridge.update(&w, |c| c.apply(a)),
                    InputEvent::OverlayRequested => bridge.update(&w, |c| c.overlay_requested()),
                    InputEvent::Pads(n) => bridge.update(&w, |c| c.set_pads(n)),
                    InputEvent::Pad { connected, name, battery } => bridge.update(&w, |c| {
                        c.toast_pad(connected, &name, battery);
                        Vec::new()
                    }),
                }
            }
            for events in &events {
                while let Ok(ev) = events.try_recv() {
                    bridge.update(&w, |c| c.apply_event(ev));
                }
            }
        });
    }

    window.show()?;
    slint::run_event_loop_until_quit()
}

/// Shows the stream hint as a band across the top of the screen, at the size of the window's width (the main window
/// is fullscreen, so that is the screen). It takes no focus: see `x11.rs` for the window's X11 side.
fn show_hint(hint: &HintWindow, main: &MainWindow) {
    let scale = main.window().scale_factor();
    let text_scale = main.global::<Theme>().get_scale();
    let width = main.window().size().to_logical(scale).width;
    hint.global::<hint_window::Theme>().set_scale(text_scale);
    if let Err(e) = hint.show() {
        eprintln!("luna: stream hint: {e}");
    }
    // After the show: before it, the window manager placed the window where it liked.
    hint.window().set_size(slint::LogicalSize::new(width, 88.0 * text_scale));
    hint.window().set_position(slint::LogicalPosition::new(0.0, 0.0));
}

/// The emblem at the top, at its size on screen: the text size and the window's scale factor (`emblem.rs`).
fn draw_emblem(w: &MainWindow, emblem: &RefCell<emblem::Emblem>) {
    let theme = w.global::<Theme>();
    let logical = theme.get_emblem_size() * theme.get_scale();
    if let Some((px, rgba)) = emblem.borrow_mut().update(logical, w.window().scale_factor()) {
        let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&rgba, px, px);
        w.set_emblem(Image::from_rgba8_premultiplied(buffer));
    }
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
    boot::draw(w, core);
    save::draw(w, core);
    confirm::draw(w, core);
    network::draw(w, core);
    netconf::draw(w, core);
    bluetooth::draw(w, core);
    audio::draw(w, core);
    display::draw(w, core);
    system::draw(w, core);
    pair::draw(w, core);
    draw_keyboard(w, core);
    settings::draw(w, core);
    power::draw(w, core);
    overlay::draw(w, core);

    // Switches the language live when it changes.
    let lang = settings::lang_code(core);
    if *applied_lang.borrow() != lang {
        if let Err(e) = slint::select_bundled_translation(lang) {
            eprintln!("luna: language {lang}: {e}");
        }
        *applied_lang.borrow_mut() = lang.to_string();
    }
}

/// The text of the open keyboard as the drawing side hands it to Slint: before and after the caret. A closed keyboard
/// gives two empty texts. A password is bullets (its length only) until the show key reveals it, and the text is
/// bullets again once it is hidden (item 62). Pure; tests in `keyboard_tests.rs`.
fn keyboard_text(kb: Option<&Keyboard>) -> (String, String) {
    kb.map(Keyboard::display).unwrap_or_default()
}

// Virtual keyboard: the open keyboard, its text around the caret, its keys and the key in focus.
fn draw_keyboard(w: &MainWindow, core: &Core) {
    let Some(kb) = core.keyboard() else {
        // Closed (confirmed, cancelled, or left the screen): the copies Slint keeps for the text are emptied too.
        w.set_kb_open(false);
        w.set_kb_before("".into());
        w.set_kb_after("".into());
        return;
    };
    let (before, after) = keyboard_text(Some(kb));
    let keys = kb.keys();
    w.set_kb_open(true);
    // The numbers are read by the .slint (`Keyboard.purpose`, `Keyboard.mode`).
    w.set_kb_purpose(match kb.purpose() {
        Purpose::AddHost => 0,
        Purpose::WifiHidden => 1,
        Purpose::WifiPassword => 2,
        Purpose::NetField(NetField::Address) => 3,
        Purpose::NetField(NetField::Prefix) => 4,
        Purpose::NetField(NetField::Gateway) => 5,
        Purpose::NetField(NetField::Dns1) => 6,
        Purpose::NetField(NetField::Dns2) => 7,
        Purpose::VaultOpen => 8,
        Purpose::VaultNew => 9,
        Purpose::VaultRepeat => 10,
        Purpose::VaultCurrent => 11,
    });
    w.set_kb_mode(match kb.mode() {
        Mode::Text => 0,
        Mode::Password => 1,
        Mode::Ip => 2,
    });
    w.set_kb_before(before.into());
    w.set_kb_after(after.into());
    w.set_kb_invalid(kb.invalid());
    w.set_kb_shown(kb.shown());
    w.set_kb_focus(kb.focus() as i32);
    w.set_kb_target(core.net().password_target().unwrap_or("").into());
    let items: Vec<KeyItem> = keys.iter().enumerate().map(|(i, k)| keyboard_key(k, i == kb.focus())).collect();
    w.set_kb_keys(ModelRc::new(VecModel::from(items)));
}

fn keyboard_key(k: &Key, focused: bool) -> KeyItem {
    // Only a character is text of its own; the other keys are named in the .slint (translated there).
    let label = match k.kind {
        KeyKind::Char(c) => c.to_string(),
        _ => String::new(),
    };
    KeyItem {
        kind: k.kind.code(),
        label: label.into(),
        row: k.row as i32,
        col: k.col as i32,
        span: k.span as i32,
        focused,
    }
}
