//! Direction repeat (D-pad and left analog stick). Pure: the caller passes time in ms.
//! A held direction fires on press, waits `INITIAL_MS`, then repeats every `EVERY_MS`.

use crate::core::Action;

pub const INITIAL_MS: u64 = 400;
pub const EVERY_MS: u64 = 120;

#[derive(Debug, Default)]
pub struct Repeat {
    held: Option<Action>,
    next_at: u64,
}

impl Repeat {
    /// A new press returns the action right away. Pressing the same direction again without release returns nothing.
    pub fn press(&mut self, action: Action, now_ms: u64) -> Option<Action> {
        if self.held == Some(action) {
            return None;
        }
        self.held = Some(action);
        self.next_at = now_ms + INITIAL_MS;
        Some(action)
    }

    pub fn release(&mut self, action: Action) {
        if self.held == Some(action) {
            self.held = None;
        }
    }

    /// Call on every loop pass: returns the repeated action when it is due.
    pub fn tick(&mut self, now_ms: u64) -> Option<Action> {
        let action = self.held?;
        if now_ms < self.next_at {
            return None;
        }
        self.next_at = now_ms + EVERY_MS;
        Some(action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn press_fires_immediately_and_is_not_duplicated() {
        let mut r = Repeat::default();
        assert_eq!(r.press(Action::Down, 0), Some(Action::Down));
        assert_eq!(r.press(Action::Down, 10), None);
    }

    #[test]
    fn repeats_after_initial_delay_at_steady_rate() {
        let mut r = Repeat::default();
        r.press(Action::Down, 0);
        assert_eq!(r.tick(399), None);
        assert_eq!(r.tick(400), Some(Action::Down));
        assert_eq!(r.tick(519), None);
        assert_eq!(r.tick(520), Some(Action::Down));
    }

    #[test]
    fn release_stops_repeat() {
        let mut r = Repeat::default();
        r.press(Action::Up, 0);
        r.release(Action::Up);
        assert_eq!(r.tick(5000), None);
    }

    #[test]
    fn releasing_another_direction_keeps_the_current_one() {
        let mut r = Repeat::default();
        r.press(Action::Left, 0);
        r.release(Action::Right);
        assert_eq!(r.tick(400), Some(Action::Left));
    }
}
