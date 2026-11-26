//! Stream: Accept on an app runs `moonlight stream <host> "<app>"`. While it runs, `playing` is set: the bridge
//! hides the Luna window and the core takes no controls (Moonlight has them). When the process exits, the core
//! returns to the apps with the focus on the app that was played.

use super::types::{Focus, Request};
use super::Core;

impl Core {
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

    /// `moonlight stream` exited (or could not start): the stream flag goes off, and the focus returns to
    /// the app that was played, if the list still has it.
    pub(super) fn apply_stream_ended(&mut self, started: bool) -> Vec<Request> {
        let played = self.playing.take();
        self.overlay_open = false;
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
}
