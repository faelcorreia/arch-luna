//! Audio owner: the outputs of PipeWire (PulseAudio's `pactl`), the volume and mute of the default output, the HDMI
//! profiles, the output rules (`audio/policy.rs`) and the short test sound (`audio/chime.rs`). It absorbs moon-audio.
//! A `pactl subscribe` child wakes the loop and the loop also reads every 3 s; the child is killed when the returned
//! `Subscription` is dropped (at the end of `main`). The loop's answers are `Event::Audio` (a fresh read after each
//! request and each tick), `Event::AudioResult` (a user request), `Event::ConfigDirty` (a chosen output).
//! The server is reached through the `Pulse` trait, so the loop is tested with a fake (`audio/fake.rs`, `audio/tests.rs`).

mod chime;
mod parse;
mod pactl;
mod policy;
#[cfg(test)]
mod fake;
#[cfg(test)]
mod tests;

pub use pactl::Subscription;

use crate::core::{AudioSnapshot, Event, Request};
use policy::{Memory, Step, DEFAULT_SINK};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

/// How often the loop reads without an event.
const TICK: Duration = Duration::from_secs(3);
/// How long a Bluetooth output asked for may take to show up as a sink.
const PREFER_WAIT: Duration = Duration::from_secs(30);

/// `pref`: the output the user chose (`prefs.toml`, "" none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub sink: String,
}

/// What the owner needs from the sound server. `apply` runs one change; `read` gives the whole state.
pub trait Pulse: Send {
    fn read(&mut self) -> Result<AudioSnapshot, String>;
    fn apply(&mut self, step: &Step) -> Result<(), String>;
    /// Plays the short test sound on the default output.
    fn chime(&mut self) -> Result<(), String>;
}

/// Starts the owner thread. Returns the request sender, the events, and the `pactl subscribe` guard: keep it alive
/// for the life of the program (`None` when it could not start; the loop then reads on its timer only).
pub fn spawn(settings: Settings) -> (Sender<Request>, Receiver<Event>, Option<Subscription>) {
    let (req_tx, req_rx) = mpsc::channel();
    let (ev_tx, ev_rx) = mpsc::channel();
    let subscription = match pactl::subscribe(req_tx.clone()) {
        Ok(s) => Some(s),
        Err(e) => {
            eprintln!("luna: audio events: {e}; reading every 3 s");
            None
        }
    };
    let spawned = thread::Builder::new().name("luna-audio".into()).spawn(move || {
        serve(&mut pactl::Pactl, settings.sink, &req_rx, &ev_tx);
    });
    if let Err(e) = spawned {
        eprintln!("luna: audio thread: {e}");
    }
    (req_tx, ev_rx, subscription)
}

/// The state the loop keeps: the chosen output and what the policy remembers.
struct Owner {
    pref: String,
    mem: Memory,
}

/// Runs until the requests are closed. Reads and applies the policy once at the start, then answers each request
/// and each tick.
pub fn serve(pulse: &mut dyn Pulse, pref: String, jobs: &Receiver<Request>, out: &Sender<Event>) {
    let mut owner = Owner { pref, mem: Memory::default() };
    if !publish(pulse, &mut owner, out) {
        return;
    }
    loop {
        let alive = match jobs.recv_timeout(TICK) {
            Ok(req) => handle(req, pulse, &mut owner, out),
            Err(RecvTimeoutError::Timeout) => publish(pulse, &mut owner, out),
            Err(RecvTimeoutError::Disconnected) => false,
        };
        if !alive {
            return;
        }
    }
}

/// Answers one request. False when the core is gone. Requests of other owners are ignored.
fn handle(req: Request, pulse: &mut dyn Pulse, owner: &mut Owner, out: &Sender<Event>) -> bool {
    match req {
        Request::AudioRefresh => publish(pulse, owner, out),
        Request::AudioSetSink { name } => {
            owner.pref = name.clone();
            owner.mem.forget_override();
            let steps = [Step::SetDefault(name.clone()), Step::Mute { sink: name, muted: false }];
            let ok = apply_all(pulse, &steps);
            let mut alive = reply(out, ok);
            if ok {
                alive = alive && out.send(Event::ConfigDirty).is_ok();
                // The chosen output confirms itself with the short sound.
                if let Err(e) = pulse.chime() {
                    eprintln!("luna: audio sound: {e}");
                }
            }
            alive && publish(pulse, owner, out)
        }
        Request::AudioSetProfile { card, profile } => {
            let ok = apply_all(pulse, &[Step::SetProfile { card, profile }]);
            reply(out, ok) && publish(pulse, owner, out)
        }
        Request::AudioSetVolume(percent) => {
            let ok = apply_all(pulse, &[Step::Volume { sink: DEFAULT_SINK.into(), percent }]);
            reply(out, ok) && publish(pulse, owner, out)
        }
        Request::AudioSetMute(muted) => {
            let ok = apply_all(pulse, &[Step::Mute { sink: DEFAULT_SINK.into(), muted }]);
            reply(out, ok) && publish(pulse, owner, out)
        }
        Request::AudioTestSound => {
            let ok = match pulse.chime() {
                Ok(()) => true,
                Err(e) => {
                    eprintln!("luna: audio sound: {e}");
                    false
                }
            };
            reply(out, ok)
        }
        Request::PreferAudioSink { address } => {
            owner.mem.prefer_bluetooth(&address, Instant::now() + PREFER_WAIT);
            publish(pulse, owner, out)
        }
        _ => true,
    }
}

/// Reads, applies the policy's steps, and sends the state after them. A failed read sends an empty state and
/// changes nothing (the policy must not see a missing server as "no sinks"). False when the core is gone.
fn publish(pulse: &mut dyn Pulse, owner: &mut Owner, out: &Sender<Event>) -> bool {
    let read = match pulse.read() {
        Ok(read) => read,
        Err(e) => {
            eprintln!("luna: audio read: {e}");
            return out.send(Event::Audio(AudioSnapshot::default())).is_ok();
        }
    };
    let steps = policy::plan(&read, &owner.pref, &mut owner.mem, Instant::now());
    let changed = !steps.is_empty();
    for step in &steps {
        if let Err(e) = pulse.apply(step) {
            eprintln!("luna: audio {step:?}: {e}");
        }
    }
    let snapshot = if changed { pulse.read().unwrap_or(read) } else { read };
    out.send(Event::Audio(snapshot)).is_ok()
}

/// Applies the steps in order; false at the first one that fails.
fn apply_all(pulse: &mut dyn Pulse, steps: &[Step]) -> bool {
    steps.iter().all(|step| match pulse.apply(step) {
        Ok(()) => true,
        Err(e) => {
            eprintln!("luna: audio {step:?}: {e}");
            false
        }
    })
}

fn reply(out: &Sender<Event>, ok: bool) -> bool {
    out.send(Event::AudioResult { ok }).is_ok()
}
