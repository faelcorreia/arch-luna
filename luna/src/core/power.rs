//! Power off: the intent only. The owner `adapters/power.rs` does not exist yet (slice 18).

use super::types::Request;
use super::Core;

impl Core {
    /// Accept on item `i` of Power: item 0 asks for power off, nothing else.
    pub(super) fn activate_power(&mut self, i: usize) -> Vec<Request> {
        if i == 0 {
            vec![Request::PowerOff]
        } else {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::types::{Action, Tab};
    use super::*;

    #[test]
    fn power_off_only_emits_intent() {
        let mut c = Core::new("pt_BR", 100);
        c.apply(Action::TabNext);
        c.apply(Action::TabNext);
        c.apply(Action::Down);
        assert!(c.apply(Action::Accept) == vec![Request::PowerOff]);
        assert_eq!(c.tab(), Tab::Power);
    }
}
