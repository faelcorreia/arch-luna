//! Navigation tests: tabs, focus, the Wi-Fi and Network screens' routing, and the add-host flow.

use super::*;
use crate::core::{Host, KeyKind, PairState};

/// Settings with the focus on its first item.
fn on_settings() -> Core {
    let mut c = Core::new("pt_BR", 100);
    c.apply(Action::TabNext);
    c.apply(Action::Down);
    c
}

/// Empty Home with the focus on the add card (its only item).
fn on_add_card() -> Core {
    let mut c = Core::new("pt_BR", 100);
    c.apply(Action::Down);
    assert_eq!(c.focus(), Focus::Item(0));
    c
}

#[test]
fn empty_home_has_the_add_card_as_its_only_item() {
    let mut c = Core::new("pt_BR", 100);
    assert_eq!(c.focus(), Focus::Tabs);
    c.apply(Action::Down);
    assert_eq!(c.focus(), Focus::Item(0), "the add card is focusable on an empty Home");
    c.apply(Action::Right);
    assert_eq!(c.focus(), Focus::Item(0), "nothing to the right of the add card");
    c.apply(Action::Up);
    assert_eq!(c.focus(), Focus::Tabs);
    c.apply(Action::Right);
    assert_eq!(c.tab(), Tab::Settings, "the tab bar still switches tabs");
    assert_eq!(c.focus(), Focus::Tabs, "left/right on the tab bar keeps the focus there");
    c.apply(Action::Down);
    assert_eq!(c.focus(), Focus::Item(0), "down goes into the items of Settings");
}

#[test]
fn tabs_cycle_and_reset_focus() {
    let mut c = Core::new("pt_BR", 100);
    c.apply(Action::TabNext);
    assert_eq!(c.tab(), Tab::Settings);
    c.apply(Action::Down);
    c.apply(Action::Down);
    assert_eq!(c.focus(), Focus::Item(1));
    c.apply(Action::TabPrev);
    assert_eq!((c.tab(), c.focus()), (Tab::Home, Focus::Item(0)));
    c.apply(Action::TabPrev);
    assert_eq!((c.tab(), c.focus()), (Tab::Power, Focus::Item(0)));
    c.apply(Action::TabNext);
    assert_eq!(c.tab(), Tab::Home);
    c.apply(Action::Up);
    assert_eq!((c.tab(), c.focus()), (Tab::Home, Focus::Tabs));
    c.apply(Action::TabPrev);
    assert_eq!((c.tab(), c.focus()), (Tab::Power, Focus::Tabs));
    c.apply(Action::Down);
    assert_eq!(c.focus(), Focus::Item(0));
}

#[test]
fn focus_stays_inside_the_tab_and_up_leaves_to_the_tab_bar() {
    let mut c = Core::new("pt_BR", 100);
    c.apply(Action::TabNext);
    for _ in 0..11 {
        c.apply(Action::Down);
    }
    assert_eq!(c.focus(), Focus::Item(10), "Settings has eleven items");
    c.apply(Action::Down);
    assert_eq!(c.focus(), Focus::Item(10), "and the focus stops at the last one");
    for i in (0..10).rev() {
        c.apply(Action::Up);
        assert_eq!(c.focus(), Focus::Item(i));
    }
    c.apply(Action::Up);
    assert_eq!(c.focus(), Focus::Tabs);
}

#[test]
fn back_goes_to_home() {
    let mut c = on_settings();
    c.apply(Action::Back);
    assert_eq!((c.tab(), c.focus()), (Tab::Home, Focus::Item(0)));
}

#[test]
fn entering_home_asks_for_the_hosts() {
    let mut c = Core::new("pt_BR", 100);
    c.apply(Action::TabNext);
    assert_eq!(c.apply(Action::TabPrev), vec![Request::RefreshHosts]);
}

#[test]
fn accept_on_the_add_card_opens_the_keyboard_for_an_ip() {
    let mut c = on_add_card();
    assert!(c.apply(Action::Accept).is_empty());
    let kb = c.keyboard().expect("keyboard open");
    assert_eq!((kb.purpose(), kb.mode()), (Purpose::AddHost, Mode::Ip));
    assert_eq!(c.apply(Action::Right), Vec::new(), "the keyboard takes the d-pad, not Home");
    assert_eq!(c.focus(), Focus::Item(0), "Home keeps its focus behind the keyboard");
}

#[test]
fn a_valid_address_goes_on_to_pairing() {
    let mut c = on_add_card();
    c.apply(Action::Accept);
    c.type_text("192.168.0.10");
    let requests = c.apply(Action::Menu);
    assert_eq!(requests, vec![Request::Pair { address: "192.168.0.10".into() }]);
    assert!(c.keyboard().is_none(), "the keyboard closes");
    assert!(matches!(c.pairing(), PairState::Waiting { address, .. } if address == "192.168.0.10"));
}

#[test]
fn an_invalid_address_keeps_the_keyboard_open_and_marked() {
    let mut c = on_add_card();
    c.apply(Action::Accept);
    c.type_text("192.168.0.300");
    assert!(c.apply(Action::Menu).is_empty());
    let kb = c.keyboard().expect("still open");
    assert!(kb.invalid());
    assert_eq!(kb.text(), "192.168.0.300");
    assert!(c.pairing() == &PairState::Idle);
    c.type_text("1");
    assert!(!c.keyboard().unwrap().invalid(), "the next edit clears the mark");
}

#[test]
fn cancel_closes_the_keyboard_without_pairing() {
    let mut c = on_add_card();
    c.apply(Action::Accept);
    c.type_text("pc");
    let cancel = c.keyboard().unwrap().keys().iter().position(|k| k.kind == KeyKind::Cancel).unwrap();
    for _ in 0..50 {
        let kb = c.keyboard().unwrap();
        let (cur, target) = (kb.keys()[kb.focus()], kb.keys()[cancel]);
        if kb.focus() == cancel {
            break;
        }
        c.apply(if cur.row != target.row {
            if target.row > cur.row { Action::Down } else { Action::Up }
        } else if target.col > cur.col {
            Action::Right
        } else {
            Action::Left
        });
    }
    assert_eq!(c.keyboard().unwrap().focus(), cancel, "the cancel key is reachable");
    assert!(c.apply(Action::Accept).is_empty());
    assert!(c.keyboard().is_none());
    assert_eq!(c.pairing(), &PairState::Idle);
}

#[test]
fn hosts_arriving_first_take_the_focus_from_the_tab_bar() {
    let mut c = Core::new("pt_BR", 100);
    let host = Host { name: "PC".into(), address: "192.0.2.1".into(), paired: false, online: true };
    c.apply_event(Event::Hosts(vec![host]));
    assert_eq!(c.focus(), Focus::Item(0));
}

#[test]
fn physical_enter_with_the_keyboard_open_confirms_the_text() {
    let mut c = on_add_card();
    c.apply(Action::Accept);
    c.type_text("192.168.0.10");
    let requests = c.apply(Action::Submit);
    assert_eq!(requests, vec![Request::Pair { address: "192.168.0.10".into() }]);
    assert!(c.keyboard().is_none(), "the keyboard closes");
}

#[test]
fn physical_enter_with_the_keyboard_closed_is_accept() {
    let mut c = on_add_card();
    assert!(c.apply(Action::Submit).is_empty());
    let kb = c.keyboard().expect("Accept on the add card opens the keyboard");
    assert_eq!((kb.purpose(), kb.mode()), (Purpose::AddHost, Mode::Ip));
}
