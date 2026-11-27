//! Power off: the Power tab asks first; only a confirmed yes asks for the power off (with no password in memory, at
//! once; with one, the settings are written first and the power off waits for the save).

use super::super::types::{Action, Request, Tab};
use super::super::{ConfirmKind, Core};

fn on_power() -> Core {
    let mut c = Core::new("en", 100);
    c.apply(Action::TabNext);
    c.apply(Action::TabNext);
    c.apply(Action::Down);
    c
}

#[test]
fn accept_on_power_off_asks_for_confirmation_first() {
    let mut c = on_power();
    assert_eq!(c.apply(Action::Accept), Vec::new());
    assert_eq!(c.confirm(), Some(ConfirmKind::PowerOff));
    assert_eq!(c.tab(), Tab::Power);
}

#[test]
fn cancel_on_the_popup_does_not_power_off() {
    let mut c = on_power();
    c.apply(Action::Accept);
    assert_eq!(c.apply(Action::Accept), Vec::new(), "the default focus is Cancel");
    assert_eq!(c.confirm(), None);
}

#[test]
fn a_confirmed_power_off_without_a_password_goes_at_once() {
    let mut c = on_power();
    c.apply(Action::Accept);
    c.apply(Action::Right);
    assert_eq!(c.apply(Action::Accept), vec![Request::PowerOff]);
}
