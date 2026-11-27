//! The popup's focus and answers: Cancel is the default, A confirms only on the confirm button, B always cancels.

use super::super::types::Action;
use super::super::Core;
use super::Kind;

#[test]
fn the_focus_starts_on_cancel_so_a_does_nothing() {
    let mut c = Core::new("en", 100);
    c.open_confirm(Kind::PowerOff);
    assert!(!c.confirm_yes_focused());
    assert_eq!(c.apply_confirm(Action::Accept), None);
    assert_eq!(c.confirm(), None, "A on Cancel closes the popup");
}

#[test]
fn a_on_confirm_answers_yes_and_closes() {
    let mut c = Core::new("en", 100);
    c.open_confirm(Kind::DeleteVault);
    c.apply_confirm(Action::Right);
    assert!(c.confirm_yes_focused());
    assert_eq!(c.apply_confirm(Action::Accept), Some(Kind::DeleteVault));
    assert_eq!(c.confirm(), None);
}

#[test]
fn b_cancels_even_on_the_confirm_button() {
    let mut c = Core::new("en", 100);
    c.open_confirm(Kind::PowerOff);
    c.apply_confirm(Action::Down);
    assert_eq!(c.apply_confirm(Action::Back), None);
    assert_eq!(c.confirm(), None);
}
