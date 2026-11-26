//! Gamepad (gilrs) to core action mapping. Pure: no state, no I/O.
//! Guide (Mode) is ignored: it belongs to the host's Steam. Select is not an action: it only joins the overlay combo.

use crate::core::Action;
use gilrs::Button;

/// Buttons with a direct action. D-pad is here too, but the loop sends it through repeat.
pub fn button_action(b: Button) -> Option<Action> {
    Some(match b {
        Button::DPadUp => Action::Up,
        Button::DPadDown => Action::Down,
        Button::DPadLeft => Action::Left,
        Button::DPadRight => Action::Right,
        Button::South => Action::Accept,
        Button::East => Action::Back,
        Button::LeftTrigger => Action::TabPrev,
        Button::RightTrigger => Action::TabNext,
        Button::Start => Action::Menu,
        // Only the virtual keyboard uses these: X a space, Y upper case.
        Button::West => Action::Space,
        Button::North => Action::Shift,
        _ => return None,
    })
}

/// Direction from the left analog stick. Below 0.5 is the dead zone; the dominant axis decides.
/// Positive Y is up (gilrs convention).
pub fn stick_dir(x: f32, y: f32) -> Option<Action> {
    const THRESHOLD: f32 = 0.5;
    if x.abs().max(y.abs()) < THRESHOLD {
        return None;
    }
    Some(if x.abs() >= y.abs() {
        if x > 0.0 { Action::Right } else { Action::Left }
    } else if y > 0.0 {
        Action::Up
    } else {
        Action::Down
    })
}

/// Direction actions go through repeat instead of firing once.
pub fn is_direction(a: Action) -> bool {
    matches!(a, Action::Up | Action::Down | Action::Left | Action::Right)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_map_to_actions() {
        assert_eq!(button_action(Button::South), Some(Action::Accept));
        assert_eq!(button_action(Button::East), Some(Action::Back));
        assert_eq!(button_action(Button::LeftTrigger), Some(Action::TabPrev));
        assert_eq!(button_action(Button::RightTrigger), Some(Action::TabNext));
        assert_eq!(button_action(Button::Start), Some(Action::Menu));
        assert_eq!(button_action(Button::DPadDown), Some(Action::Down));
        assert_eq!(button_action(Button::West), Some(Action::Space));
        assert_eq!(button_action(Button::North), Some(Action::Shift));
    }

    #[test]
    fn guide_and_select_are_ignored() {
        assert_eq!(button_action(Button::Mode), None);
        assert_eq!(button_action(Button::Select), None);
    }

    #[test]
    fn stick_respects_dead_zone_and_dominant_axis() {
        assert_eq!(stick_dir(0.3, 0.2), None);
        assert_eq!(stick_dir(0.9, 0.1), Some(Action::Right));
        assert_eq!(stick_dir(-0.9, 0.1), Some(Action::Left));
        assert_eq!(stick_dir(0.1, 0.9), Some(Action::Up));
        assert_eq!(stick_dir(0.1, -0.9), Some(Action::Down));
        assert_eq!(stick_dir(0.6, -0.7), Some(Action::Down));
    }

    #[test]
    fn only_directions_repeat() {
        assert!(is_direction(Action::Up));
        assert!(!is_direction(Action::Accept));
    }
}
