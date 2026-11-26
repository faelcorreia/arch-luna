//! Pairing: the PIN screen. Accept on an unpaired host starts it; the owner makes the PIN and runs
//! `moonlight pair`; the result comes back as `PairResult`. While it waits the screen takes no controls
//! (the Moonlight window is on top); after the result, Accept or Back closes it.

use super::types::{Action, Event, Request};
use super::Core;

/// The pairing screen. `pin` is `None` until the owner has made it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PairState {
    Idle,
    Waiting { name: String, address: String, pin: Option<String> },
    Done { name: String, address: String },
    Failed { name: String, address: String },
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
        self.pairing = PairState::Waiting { name, address: address.clone(), pin: None };
        vec![Request::Pair { address }]
    }

    /// Controls while the screen is open: nothing while waiting; Accept or Back closes the result.
    pub(super) fn apply_pairing(&mut self, action: Action) -> Vec<Request> {
        let waiting = matches!(self.pairing, PairState::Waiting { .. });
        if !waiting && matches!(action, Action::Accept | Action::Back) {
            self.pairing = PairState::Idle;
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
            &PairState::Waiting { name: "New PC".into(), address: "10.0.0.8".into(), pin: None }
        );
    }

    #[test]
    fn pin_arrives_and_the_screen_waits_without_controls() {
        let mut c = unpaired_home();
        c.apply(Action::Down);
        c.apply(Action::Accept);
        c.apply_event(Event::PairPin { address: "10.0.0.8".into(), pin: "0421".into() });
        assert!(matches!(c.pairing(), PairState::Waiting { pin: Some(p), .. } if p == "0421"));
        assert!(c.apply(Action::Back).is_empty());
        c.apply(Action::TabNext);
        assert_eq!(c.tab(), Tab::Home, "tabs are blocked while pairing");
        assert!(matches!(c.pairing(), PairState::Waiting { .. }), "Back does not cancel the wait");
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
