//! Display owner: the outputs (`xrandr --query`, parsed in `display/parse.rs`) and the screen modes, applied with the
//! `moon-display` script (its path is in the config). Each command has a time limit. The mode preference is applied
//! once at start, unless it is auto (what `moon-session` already ran at boot). Answers: `Event::Display` after each
//! request, `Event::DisplayResult` for a mode change, and `Event::ConfigDirty` after a mode change that worked. The
//! commands go through the `Screens` trait, so the loop is tested with a fake (`display/tests.rs`).

mod parse;
#[cfg(test)]
mod tests;

use crate::core::{DisplayMode, DisplaySnapshot, Event, Request};
use crate::adapters::timed::{self, RunError};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

/// `xrandr --query` is quick; a mode change may take a few seconds while the outputs train.
const READ_LIMIT: Duration = Duration::from_secs(5);
const APPLY_LIMIT: Duration = Duration::from_secs(15);

/// `moon_display`: the script's path (a bare name is looked up in PATH). `initial`: the mode of the preference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub moon_display: String,
    pub initial: DisplayMode,
}

/// What the owner needs from the screens: their state, and a mode change.
pub trait Screens: Send {
    fn outputs(&mut self) -> Result<DisplaySnapshot, String>;
    fn apply(&mut self, mode: &DisplayMode) -> Result<(), String>;
}

/// The real screens: `xrandr` for the read, `moon-display` for the changes.
pub struct Real {
    pub moon_display: String,
}

impl Screens for Real {
    fn outputs(&mut self) -> Result<DisplaySnapshot, String> {
        let text = timed::output("xrandr", &["--query"], READ_LIMIT).map_err(describe)?;
        parse::outputs(&text)
    }

    fn apply(&mut self, mode: &DisplayMode) -> Result<(), String> {
        let args: Vec<&str> = match mode {
            DisplayMode::Auto => vec!["auto"],
            DisplayMode::Mirror => vec!["mirror"],
            DisplayMode::Extend => vec!["extend"],
            DisplayMode::Only(output) => vec!["only", output.as_str()],
        };
        timed::status(&self.moon_display, &args, APPLY_LIMIT).map_err(describe)
    }
}

fn describe(e: RunError) -> String {
    match e {
        RunError::NotFound => "not installed".into(),
        RunError::Failed(m) => m,
    }
}

/// Starts the owner thread. The receiver gets `Event`s; requests go to the returned sender.
pub fn spawn(settings: Settings) -> (Sender<Request>, Receiver<Event>) {
    let (req_tx, req_rx) = mpsc::channel();
    let (ev_tx, ev_rx) = mpsc::channel();
    let spawned = thread::Builder::new().name("luna-display".into()).spawn(move || {
        let mut screens = Real { moon_display: settings.moon_display };
        serve(&mut screens, settings.initial, &req_rx, &ev_tx);
    });
    if let Err(e) = spawned {
        eprintln!("luna: display thread: {e}");
    }
    (req_tx, ev_rx)
}

/// Runs until the requests are closed: applies the preference, sends the state, then answers each request.
pub fn serve(screens: &mut dyn Screens, initial: DisplayMode, jobs: &Receiver<Request>, out: &Sender<Event>) {
    if initial != DisplayMode::Auto {
        if let Err(e) = screens.apply(&initial) {
            eprintln!("luna: display {initial:?}: {e}");
        }
    }
    if !publish(screens, out) {
        return;
    }
    while let Ok(req) = jobs.recv() {
        if !handle(req, screens, out) {
            return;
        }
    }
}

/// Answers one request. False when the core is gone. Requests of other owners are ignored.
fn handle(req: Request, screens: &mut dyn Screens, out: &Sender<Event>) -> bool {
    match req {
        Request::DisplayRefresh => publish(screens, out),
        Request::DisplayApply(mode) => {
            let ok = match screens.apply(&mode) {
                Ok(()) => true,
                Err(e) => {
                    eprintln!("luna: display {mode:?}: {e}");
                    false
                }
            };
            if out.send(Event::DisplayResult { ok }).is_err() {
                return false;
            }
            if ok && out.send(Event::ConfigDirty).is_err() {
                return false;
            }
            publish(screens, out)
        }
        _ => true,
    }
}

/// Reads the outputs and sends them. A failed read sends an empty list.
fn publish(screens: &mut dyn Screens, out: &Sender<Event>) -> bool {
    let snapshot = screens.outputs().unwrap_or_else(|e| {
        eprintln!("luna: display read: {e}");
        DisplaySnapshot::default()
    });
    out.send(Event::Display(snapshot)).is_ok()
}
