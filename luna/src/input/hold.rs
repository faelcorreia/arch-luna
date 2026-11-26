//! Pure detector for "Select+Start held for N ms" (overlay). No clock of its own: the caller passes
//! time in ms. Fires once per press; does not fire if another button joins in the middle
//! (the native Moonlight combo, Select+Start+LB+RB, must not open the overlay).

/// State of the relevant buttons at the time of `update`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pressed {
    pub select: bool,
    pub start: bool,
    /// Some button other than Select and Start is pressed.
    pub other: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlayHold {
    hold_ms: u64,
    armed: bool,
    since: Option<u64>,
    blocked: bool,
    fired: bool,
}

impl OverlayHold {
    pub fn new(hold_ms: u64) -> OverlayHold {
        OverlayHold { hold_ms, armed: false, since: None, blocked: false, fired: false }
    }

    /// Only armed while a stream runs (decided by the core). Disarming resets the timer.
    pub fn set_armed(&mut self, on: bool) {
        self.armed = on;
        if !on {
            self.reset();
        }
    }

    /// Returns `true` exactly once, when the combo has been held for `hold_ms`.
    pub fn update(&mut self, now_ms: u64, p: Pressed) -> bool {
        if !self.armed || !(p.select && p.start) {
            self.reset();
            return false;
        }
        if p.other {
            // Combo with another button (e.g. Select+Start+LB+RB): cancel until Select or Start is released.
            self.since = None;
            self.blocked = true;
            return false;
        }
        if self.blocked || self.fired {
            return false;
        }
        let since = *self.since.get_or_insert(now_ms);
        if now_ms.saturating_sub(since) >= self.hold_ms {
            self.fired = true;
            return true;
        }
        false
    }

    fn reset(&mut self) {
        self.since = None;
        self.blocked = false;
        self.fired = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMBO: Pressed = Pressed { select: true, start: true, other: false };
    const RELEASED: Pressed = Pressed { select: false, start: false, other: false };

    fn armed(ms: u64) -> OverlayHold {
        let mut h = OverlayHold::new(ms);
        h.set_armed(true);
        h
    }

    #[test]
    fn fires_once_after_two_seconds() {
        let mut h = armed(2000);
        assert!(!h.update(0, COMBO));
        assert!(!h.update(1999, COMBO));
        assert!(h.update(2000, COMBO));
        assert!(!h.update(2500, COMBO), "holding longer does not repeat");
        assert!(!h.update(3000, COMBO));
    }

    #[test]
    fn releasing_before_two_seconds_does_not_fire() {
        let mut h = armed(2000);
        h.update(0, COMBO);
        h.update(1500, RELEASED);
        assert!(!h.update(1600, COMBO), "the count restarts when pressed again");
        assert!(h.update(3600, COMBO));
    }

    #[test]
    fn native_combo_with_lb_rb_does_not_fire() {
        let mut h = armed(2000);
        h.update(0, COMBO);
        let with_lb = Pressed { other: true, ..COMBO };
        assert!(!h.update(500, with_lb));
        assert!(!h.update(2500, with_lb));
        assert!(!h.update(3000, COMBO), "releasing LB does not unblock: the combo must be released");
        assert!(!h.update(6000, COMBO));
    }

    #[test]
    fn disarmed_never_fires() {
        let mut h = OverlayHold::new(2000);
        assert!(!h.update(0, COMBO));
        assert!(!h.update(5000, COMBO));
        h.set_armed(true);
        h.update(6000, COMBO);
        h.set_armed(false);
        assert!(!h.update(9000, COMBO), "disarming mid-hold resets the count");
    }

    #[test]
    fn new_press_fires_again() {
        let mut h = armed(2000);
        h.update(0, COMBO);
        assert!(h.update(2000, COMBO));
        h.update(2100, RELEASED);
        h.update(2200, COMBO);
        assert!(h.update(4200, COMBO));
    }
}
