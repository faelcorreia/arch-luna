//! `pactl`: the reads and the changes of the audio owner, and `pactl subscribe`, the child whose events wake the loop.
//! Every call has a time limit (`timed`). The subscription is killed when its value is dropped.

use super::chime;
use super::parse;
use super::policy::Step;
use super::Pulse;
use crate::adapters::timed::{self, RunError};
use crate::core::{AudioSnapshot, Request};
use std::io::{BufRead, BufReader};
use std::process::Child;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(5);

/// The real owner: `pactl` on PipeWire's PulseAudio server (or on PulseAudio itself).
pub struct Pactl;

impl Pulse for Pactl {
    fn read(&mut self) -> Result<AudioSnapshot, String> {
        let sinks = pactl(&["-f", "json", "list", "sinks"])?;
        let cards = pactl(&["-f", "json", "list", "cards"])?;
        let info = pactl(&["-f", "json", "info"])?;
        parse::snapshot(&sinks, &cards, &info)
    }

    fn apply(&mut self, step: &Step) -> Result<(), String> {
        let args: Vec<String> = match step {
            Step::SetDefault(name) => vec!["set-default-sink".into(), name.clone()],
            Step::Mute { sink, muted } => vec!["set-sink-mute".into(), sink.clone(), if *muted { "1" } else { "0" }.into()],
            Step::Volume { sink, percent } => vec!["set-sink-volume".into(), sink.clone(), format!("{percent}%")],
            Step::SetProfile { card, profile } => vec!["set-card-profile".into(), card.clone(), profile.clone()],
        };
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        pactl(&refs).map(|_| ())
    }

    fn chime(&mut self) -> Result<(), String> {
        chime::play()
    }
}

fn pactl(args: &[&str]) -> Result<String, String> {
    timed::output("pactl", args, LIMIT).map_err(|e| match e {
        RunError::NotFound => "pactl is not installed".into(),
        RunError::Failed(m) => m,
    })
}

/// The `pactl subscribe` child. Each line it prints sends `Request::AudioRefresh`. Dropping it kills the child.
pub struct Subscription {
    child: Child,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The events that change what the owner reads: sinks, cards and the server's default. Client events (every `pactl`
/// call connects and leaves one) and stream events do not, and would make the owner wake itself up.
pub fn relevant(line: &str) -> bool {
    line.contains(" on sink ") || line.contains(" on card ") || line.contains(" on server")
}

/// Starts `pactl subscribe`. Its lines are read on their own thread, so nothing waits on the child.
pub fn subscribe(wake: Sender<Request>) -> Result<Subscription, String> {
    let mut child = timed::spawn_lines("pactl", &["subscribe"]).map_err(|e| match e {
        RunError::NotFound => "pactl is not installed".to_string(),
        RunError::Failed(m) => m,
    })?;
    let stdout = child.stdout.take().ok_or("pactl subscribe: no output")?;
    // Owning the child first means a failed thread still kills it on the way out.
    let subscription = Subscription { child };
    thread::Builder::new()
        .name("luna-audio-events".into())
        .spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if relevant(&line) && wake.send(Request::AudioRefresh).is_err() {
                    break;
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(subscription)
}

#[cfg(test)]
mod tests {
    use super::relevant;

    #[test]
    fn only_sink_card_and_server_events_wake_the_owner() {
        assert!(relevant("Event 'change' on sink #52"));
        assert!(relevant("Event 'new' on card #3"));
        assert!(relevant("Event 'change' on server #0"));
        assert!(!relevant("Event 'new' on client #65"), "every pactl call is a client");
        assert!(!relevant("Event 'remove' on client #65"));
        assert!(!relevant("Event 'change' on sink-input #9"), "streams are not outputs");
    }
}
