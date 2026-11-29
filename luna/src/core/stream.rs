//! Stream: Accept on an app runs `moonlight stream <host> "<app>"`. While it runs, `playing` is set: the bridge
//! hides the Luna window and the core takes no controls (Moonlight has them). When the process exits, the core
//! returns to the apps with the focus on the app that was played.
//!
//! The stream hint (item 53): when the process has started, a band with the quit keys shows over Moonlight for
//! `length` (`stream_hint_ms`, config; 0 turns it off), once per stream. The bridge shows its window
//! (`ui_bridge/mod.rs`); the core only says when it is on.

use super::types::{Focus, Request};
use super::Core;
use std::time::Duration;

/// The stream hint: how long it stays (its length) and when it leaves the screen (the core's clock). `None` when
/// it is not on.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Hint {
    length: Duration,
    until: Option<Duration>,
}

impl Hint {
    /// Takes the hint off now (the overlay covers it, or the stream ended); it does not come back for this stream.
    pub(super) fn cancel(&mut self) {
        self.until = None;
    }
}

impl Core {
    /// The length of the stream hint (config `stream_hint_ms`; zero turns it off).
    pub fn set_stream_hint(&mut self, length: Duration) {
        self.hint.length = length;
    }

    /// The stream hint is on screen now: a stream runs, the overlay is down and the time is not over.
    pub fn stream_hint_shown(&self) -> bool {
        self.playing.is_some() && !self.overlay_open && self.hint.until.is_some_and(|until| self.clock < until)
    }

    /// Takes the hint away once its time is over (the bridge calls it on each tick). True when it went off.
    pub fn expire_stream_hint(&mut self) -> bool {
        match self.hint.until {
            Some(until) if self.clock >= until => {
                self.hint.until = None;
                true
            }
            _ => false,
        }
    }

    /// The app being streamed, if any.
    pub fn playing(&self) -> Option<&str> {
        self.playing.as_deref()
    }

    /// The last stream could not start: Home says so until the next Accept.
    pub fn stream_failed(&self) -> bool {
        self.stream_failed
    }

    /// Accept on an app of the chosen host.
    pub(super) fn start_stream(&mut self, app: String) -> Vec<Request> {
        let Some(address) = self.selected.clone() else { return Vec::new() };
        self.playing = Some(app.clone());
        self.overlay_open = false;
        vec![Request::Stream { address, app }]
    }

    /// `moonlight stream` has started: the hint goes on for its length (once: this comes once per stream).
    pub(super) fn apply_stream_started(&mut self) -> Vec<Request> {
        if self.playing.is_some() && !self.hint.length.is_zero() {
            self.hint.until = Some(self.clock + self.hint.length);
        }
        Vec::new()
    }

    /// `moonlight stream` exited (or could not start): the stream flag goes off, and the focus returns to
    /// the app that was played, if the list still has it.
    pub(super) fn apply_stream_ended(&mut self, started: bool) -> Vec<Request> {
        let played = self.playing.take();
        self.overlay_open = false;
        self.hint.cancel();
        self.stream_failed = !started;
        if let Some(name) = played {
            if let Some(k) = self.apps.iter().position(|a| a.name == name) {
                self.focus = Focus::Item(self.home_row() + k);
            }
        }
        self.clamp_focus();
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::super::types::{Action, App, Event, Host, Tab};
    use super::*;

    /// Home with one paired host and two apps, the app grid focused on the second app.
    fn playing_second_app() -> Core {
        let mut c = Core::new("pt_BR", 100);
        c.apply_event(Event::Hosts(vec![Host {
            name: "PC".into(),
            address: "10.0.0.1".into(),
            paired: true,
            online: true,
        }]));
        c.apply_event(Event::Apps {
            address: "10.0.0.1".into(),
            result: Ok(vec![
                App { id: 1, name: "Desktop".into() },
                App { id: 2, name: "Steam".into() },
            ]),
        });
        c.apply(Action::Down); // host -> first app
        c.apply(Action::Right); // -> second app
        c
    }

    #[test]
    fn accept_on_an_app_asks_for_the_stream_by_name() {
        let mut c = playing_second_app();
        let reqs = c.apply(Action::Accept);
        assert_eq!(reqs, vec![Request::Stream { address: "10.0.0.1".into(), app: "Steam".into() }]);
        assert_eq!(c.playing(), Some("Steam"));
        assert!(c.overlay_armed(), "the overlay is armed while a stream runs");
    }

    #[test]
    fn controls_are_ignored_while_streaming() {
        let mut c = playing_second_app();
        c.apply(Action::Accept);
        assert!(c.apply(Action::TabNext).is_empty());
        assert!(c.apply(Action::Back).is_empty());
        assert_eq!(c.tab(), Tab::Home);
        assert_eq!(c.focus(), Focus::Item(3));
    }

    #[test]
    fn end_of_stream_returns_to_the_played_app() {
        let mut c = playing_second_app();
        c.apply(Action::Accept);
        c.apply(Action::Right); // ignored while streaming
        assert_eq!(c.apply_event(Event::StreamEnded { started: true }), Vec::new());
        assert_eq!(c.playing(), None);
        assert!(!c.overlay_armed());
        assert_eq!(c.focus(), Focus::Item(3), "focus is back on Steam, the app played (after the host and the add card)");
        assert!(!c.stream_failed());
    }

    #[test]
    fn a_stream_that_cannot_start_says_so_until_the_next_accept() {
        let mut c = playing_second_app();
        c.apply(Action::Accept);
        c.apply_event(Event::StreamEnded { started: false });
        assert!(c.stream_failed());
        assert_eq!(c.playing(), None);
        c.apply(Action::Accept);
        assert!(!c.stream_failed(), "the message goes away with the next Accept");
    }

    #[test]
    fn a_closed_overlay_is_closed_when_the_stream_ends() {
        let mut c = playing_second_app();
        c.apply(Action::Accept);
        c.overlay_requested();
        assert!(c.overlay_open(), "Select+Start opens it while the stream runs");
        c.apply_event(Event::StreamEnded { started: true });
        assert!(!c.overlay_open());
    }

    /// Clock at 10 s, a hint of 5 s, one stream started (the process is up).
    fn with_hint(length_ms: u64) -> Core {
        let mut c = playing_second_app();
        c.set_stream_hint(Duration::from_millis(length_ms));
        c.set_clock(Duration::from_secs(10));
        c.apply(Action::Accept);
        c
    }

    #[test]
    fn the_hint_shows_for_its_length_after_the_stream_starts() {
        let mut c = with_hint(5000);
        assert!(!c.stream_hint_shown(), "no hint before the process has started");
        c.apply_event(Event::StreamStarted);
        assert!(c.stream_hint_shown());
        c.set_clock(Duration::from_millis(14_999));
        assert!(c.stream_hint_shown());
        c.set_clock(Duration::from_secs(15));
        assert!(!c.stream_hint_shown());
        assert!(c.expire_stream_hint(), "the bridge learns that it went off");
        assert!(!c.expire_stream_hint(), "and only once");
    }

    #[test]
    fn the_hint_is_off_when_its_length_is_zero() {
        let mut c = with_hint(0);
        c.apply_event(Event::StreamStarted);
        assert!(!c.stream_hint_shown());
    }

    #[test]
    fn the_hint_goes_with_the_stream_and_with_the_overlay() {
        let mut c = with_hint(5000);
        c.apply_event(Event::StreamStarted);
        c.overlay_requested();
        assert!(!c.stream_hint_shown(), "the overlay menu covers it");
        c.close_overlay();
        assert!(!c.stream_hint_shown(), "and it does not come back after the menu");

        let mut c = with_hint(5000);
        c.apply_event(Event::StreamStarted);
        c.apply_event(Event::StreamEnded { started: true });
        assert!(!c.stream_hint_shown());
    }

    #[test]
    fn a_stream_that_cannot_start_shows_no_hint() {
        let mut c = with_hint(5000);
        c.apply_event(Event::StreamEnded { started: false });
        assert!(!c.stream_hint_shown());
    }
}
