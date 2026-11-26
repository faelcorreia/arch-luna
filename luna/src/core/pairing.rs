//! Pairing: the PIN screen. Accept on an unpaired host starts it; the owner makes the PIN and runs
//! `moonlight pair`; the result comes back as `PairResult`, or `PairTimedOut` when the PC does not answer in
//! time. While it waits the controls are only B (Back), which asks "Cancel pairing?": A confirms (the owner
//! kills its `moonlight pair`, and the screen goes back to Home), B keeps waiting. After a result, Accept or
//! Back closes it.

use super::types::{Action, Event, Request};
use super::Core;

/// The pairing screen. `pin` is `None` until the owner has made it; `asking_cancel` is the B confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PairState {
    Idle,
    Waiting { name: String, address: String, pin: Option<String>, asking_cancel: bool },
    Done { name: String, address: String },
    Failed { name: String, address: String },
    TimedOut { name: String, address: String },
}

impl Core {
    pub fn pairing(&self) -> &PairState {
        &self.pairing
    }

    /// Whether the config changed on a successful pairing (the vault saves it, slice 15).
    #[allow(dead_code)] // read by the vault autosave (slice 15)
    pub fn config_dirty(&self) -> bool {
        self.config_dirty
    }

    pub(super) fn pairing_open(&self) -> bool {
        self.pairing != PairState::Idle
    }

    /// Accept on an unpaired host: the screen opens and the owner is asked for the pairing.
    pub(super) fn start_pairing(&mut self, address: String) -> Vec<Request> {
        let name = self.hosts.iter().find(|h| h.address == address).map_or_else(|| address.clone(), |h| h.name.clone());
        self.pairing = PairState::Waiting { name, address: address.clone(), pin: None, asking_cancel: false };
        vec![Request::Pair { address }]
    }

    /// Controls while the screen is open. Waiting: B asks to cancel; in the question, A cancels (Home) and B
    /// keeps waiting. After a result, Accept or Back closes it.
    pub(super) fn apply_pairing(&mut self, action: Action) -> Vec<Request> {
        match &mut self.pairing {
            PairState::Waiting { asking_cancel, .. } => match (*asking_cancel, action) {
                (false, Action::Back) => *asking_cancel = true,
                (true, Action::Back) => *asking_cancel = false,
                (true, Action::Accept) => {
                    self.pairing = PairState::Idle;
                    return vec![Request::CancelPair];
                }
                _ => {}
            },
            _ if matches!(action, Action::Accept | Action::Back) => self.pairing = PairState::Idle,
            _ => {}
        }
        Vec::new()
    }

    pub(super) fn apply_pair_event(&mut self, event: Event) -> Vec<Request> {
        match event {
            Event::PairPin { address, pin } => {
                if let PairState::Waiting { address: a, pin: p, .. } = &mut self.pairing {
                    if *a == address {
                        *p = Some(pin);
                    }
                }
            }
            Event::PairResult { address, paired } => {
                if let PairState::Waiting { name, address: a, .. } = &self.pairing {
                    if *a == address {
                        let (name, address) = (name.clone(), address);
                        self.pairing = if paired {
                            PairState::Done { name, address }
                        } else {
                            PairState::Failed { name, address }
                        };
                    }
                }
            }
            Event::PairTimedOut { address } => {
                if let PairState::Waiting { name, address: a, .. } = &self.pairing {
                    if *a == address {
                        self.pairing = PairState::TimedOut { name: name.clone(), address };
                    }
                }
            }
            Event::ConfigDirty => self.config_dirty = true,
            _ => {}
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::super::types::{Host, Tab};
    use super::*;

    fn unpaired_home() -> Core {
        let mut c = Core::new("pt_BR", 100);
        c.apply_event(Event::Hosts(vec![Host {
            name: "New PC".into(),
            address: "10.0.0.8".into(),
            paired: false,
            online: true,
        }]));
        c
    }

    #[test]
    fn accept_on_unpaired_host_asks_for_pairing() {
        let mut c = unpaired_home();
        c.apply(Action::Down);
        let reqs = c.apply(Action::Accept);
        assert_eq!(reqs, vec![Request::Pair { address: "10.0.0.8".into() }]);
        assert_eq!(
            c.pairing(),
            &PairState::Waiting { name: "New PC".into(), address: "10.0.0.8".into(), pin: None, asking_cancel: false }
        );
    }

    #[test]
    fn pin_arrives_and_the_screen_waits_without_controls() {
        let mut c = unpaired_home();
        c.apply(Action::Down);
        c.apply(Action::Accept);
        c.apply_event(Event::PairPin { address: "10.0.0.8".into(), pin: "0421".into() });
        assert!(matches!(c.pairing(), PairState::Waiting { pin: Some(p), .. } if p == "0421"));
        assert!(c.apply(Action::Accept).is_empty(), "Accept does nothing while waiting");
        c.apply(Action::TabNext);
        assert_eq!(c.tab(), Tab::Home, "tabs are blocked while pairing");
        assert!(matches!(c.pairing(), PairState::Waiting { asking_cancel: false, .. }));
    }

    #[test]
    fn back_asks_to_cancel_and_no_keeps_waiting() {
        let mut c = unpaired_home();
        c.apply(Action::Down);
        c.apply(Action::Accept);
        assert!(c.apply(Action::Back).is_empty(), "the question asks; nothing is killed yet");
        assert!(matches!(c.pairing(), PairState::Waiting { asking_cancel: true, .. }));
        assert!(c.apply(Action::Back).is_empty(), "B in the question means no");
        assert!(matches!(c.pairing(), PairState::Waiting { asking_cancel: false, .. }));
    }

    #[test]
    fn yes_cancels_the_pairing_and_goes_home() {
        let mut c = unpaired_home();
        c.apply(Action::Down);
        c.apply(Action::Accept);
        c.apply(Action::Back);
        assert_eq!(c.apply(Action::Accept), vec![Request::CancelPair]);
        assert_eq!(c.pairing(), &PairState::Idle);
        assert!(!c.config_dirty(), "a cancel changes nothing");
    }

    #[test]
    fn a_late_result_after_cancel_is_ignored() {
        let mut c = unpaired_home();
        c.apply(Action::Down);
        c.apply(Action::Accept);
        c.apply(Action::Back);
        c.apply(Action::Accept);
        c.apply_event(Event::PairResult { address: "10.0.0.8".into(), paired: true });
        assert_eq!(c.pairing(), &PairState::Idle);
    }

    #[test]
    fn timeout_shows_the_timed_out_screen_and_accept_closes_it() {
        let mut c = unpaired_home();
        c.apply(Action::Down);
        c.apply(Action::Accept);
        c.apply_event(Event::PairTimedOut { address: "10.0.0.9".into() });
        assert!(matches!(c.pairing(), PairState::Waiting { .. }), "a timeout for another host is ignored");
        c.apply_event(Event::PairTimedOut { address: "10.0.0.8".into() });
        assert!(matches!(c.pairing(), PairState::TimedOut { name, .. } if name == "New PC"));
        assert!(c.apply(Action::Accept).is_empty());
        assert_eq!(c.pairing(), &PairState::Idle);
    }

    #[test]
    fn a_pin_for_another_host_is_ignored() {
        let mut c = unpaired_home();
        c.apply(Action::Down);
        c.apply(Action::Accept);
        c.apply_event(Event::PairPin { address: "10.0.0.9".into(), pin: "1111".into() });
        assert!(matches!(c.pairing(), PairState::Waiting { pin: None, .. }));
    }

    #[test]
    fn success_marks_config_dirty_and_closes_on_accept() {
        let mut c = unpaired_home();
        c.apply(Action::Down);
        c.apply(Action::Accept);
        c.apply_event(Event::PairResult { address: "10.0.0.8".into(), paired: true });
        c.apply_event(Event::ConfigDirty);
        assert!(matches!(c.pairing(), PairState::Done { .. }));
        assert!(c.config_dirty());
        c.apply(Action::Accept);
        assert_eq!(c.pairing(), &PairState::Idle);
    }

    #[test]
    fn failure_shows_the_failed_screen_and_back_closes_it() {
        let mut c = unpaired_home();
        c.apply(Action::Down);
        c.apply(Action::Accept);
        c.apply_event(Event::PairResult { address: "10.0.0.8".into(), paired: false });
        assert!(matches!(c.pairing(), PairState::Failed { .. }));
        assert!(!c.config_dirty(), "a failed pairing changes nothing");
        c.apply(Action::Back);
        assert_eq!(c.pairing(), &PairState::Idle);
    }
}
