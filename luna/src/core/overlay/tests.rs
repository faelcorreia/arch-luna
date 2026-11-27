use super::super::types::{Action, App, Event, Focus, Host, Request, Tab};
use super::super::Core;
use super::MenuItem;

/// Home with one paired host and two apps; a stream of the second app is running.
fn streaming() -> Core {
    let mut c = Core::new("en", 100);
    c.apply_event(Event::Hosts(vec![Host {
        name: "PC".into(),
        address: "10.0.0.1".into(),
        paired: true,
        online: true,
    }]));
    c.apply_event(Event::Apps {
        address: "10.0.0.1".into(),
        result: Ok(vec![App { id: 1, name: "Desktop".into() }, App { id: 2, name: "Steam".into() }]),
    });
    c.apply(Action::Down);
    c.apply(Action::Right);
    c.apply(Action::Accept);
    c
}

fn menu_focus(c: &Core) -> MenuItem {
    MenuItem::ALL[c.overlay_focus()]
}

#[test]
fn the_overlay_opens_on_back_to_game_and_hides_the_window_only_when_closed() {
    let mut c = streaming();
    assert!(!c.overlay_open());
    assert!(c.luna_hidden(), "while a stream runs and the overlay is down, Luna is hidden");
    c.overlay_requested();
    assert!(c.overlay_open());
    assert!(!c.luna_hidden(), "the overlay shows Luna");
    assert_eq!(menu_focus(&c), MenuItem::Back);
}

#[test]
fn the_menu_moves_within_its_items_and_does_not_wrap() {
    let mut c = streaming();
    c.overlay_requested();
    assert!(c.apply(Action::Up).is_empty());
    assert_eq!(menu_focus(&c), MenuItem::Back, "Up on the first item stays on it");
    for expected in [MenuItem::Audio, MenuItem::Display, MenuItem::Bluetooth, MenuItem::EndStream, MenuItem::QuitGame, MenuItem::PowerOff] {
        c.apply(Action::Down);
        assert_eq!(menu_focus(&c), expected);
    }
    c.apply(Action::Down);
    assert_eq!(menu_focus(&c), MenuItem::PowerOff, "Down on the last item stays on it");
    c.apply(Action::Up);
    assert_eq!(menu_focus(&c), MenuItem::QuitGame);
}

#[test]
fn back_to_game_closes_the_overlay_and_asks_nothing() {
    let mut c = streaming();
    c.overlay_requested();
    assert!(c.apply(Action::Accept).is_empty());
    assert!(!c.overlay_open());
    assert!(c.luna_hidden());
    assert_eq!(c.playing(), Some("Steam"), "the stream goes on");
}

#[test]
fn b_on_the_menu_is_back_to_game() {
    let mut c = streaming();
    c.overlay_requested();
    c.apply(Action::Down);
    c.apply(Action::Back);
    assert!(!c.overlay_open());
    assert_eq!(c.overlay_focus(), 0, "the next opening starts on Back to game");
}

#[test]
fn end_stream_and_quit_game_ask_the_owner_and_the_overlay_stays_up() {
    let mut c = streaming();
    c.overlay_requested();
    for _ in 0..4 {
        c.apply(Action::Down);
    }
    assert_eq!(c.apply(Action::Accept), vec![Request::EndStream]);
    assert!(c.overlay_open(), "the overlay stays up until the stream has ended");
    c.apply(Action::Down);
    assert_eq!(c.apply(Action::Accept), vec![Request::QuitGame { address: "10.0.0.1".into() }]);
}

#[test]
fn power_off_asks_the_same_confirmation_as_the_power_tab() {
    let mut c = streaming();
    c.overlay_requested();
    for _ in 0..6 {
        c.apply(Action::Down);
    }
    assert!(c.apply(Action::Accept).is_empty(), "no power off before the popup is answered");
    assert_eq!(c.confirm(), Some(crate::core::ConfirmKind::PowerOff));
    c.apply(Action::Right);
    assert_eq!(c.apply(Action::Accept), vec![Request::PowerOff]);
}

#[test]
fn audio_display_and_bluetooth_open_from_the_menu_and_b_returns_to_it() {
    let mut c = streaming();
    c.overlay_requested();
    c.apply(Action::Down);
    assert!(!c.apply(Action::Accept).is_empty(), "Audio asks for a fresh read");
    assert!(c.audio_open());
    assert!(!c.overlay_menu_open(), "the Audio screen is drawn, not the menu");
    c.apply(Action::Back);
    assert!(!c.audio_open());
    assert!(c.overlay_open(), "B from Audio returns to the overlay menu");
    assert_eq!(menu_focus(&c), MenuItem::Audio);
    assert!(c.overlay_menu_open());

    c.apply(Action::Down);
    c.apply(Action::Accept);
    assert!(c.display_open());
    c.apply(Action::Back);
    assert!(c.overlay_menu_open());

    c.apply(Action::Down);
    c.apply(Action::Accept);
    assert!(c.bt_open());
    c.apply(Action::Back);
    assert!(c.overlay_menu_open());
    assert_eq!(c.tab(), Tab::Home, "the stream's tab is not changed by the overlay");
}

#[test]
fn a_stream_that_ends_with_the_overlay_open_closes_it_and_lands_on_the_apps() {
    let mut c = streaming();
    c.overlay_requested();
    c.apply(Action::Down);
    c.apply(Action::Accept); // Audio open
    c.apply_event(Event::StreamEnded { started: true });
    assert!(!c.overlay_open());
    assert!(!c.audio_open(), "the screen opened from the menu is closed too");
    assert!(!c.luna_hidden());
    assert_eq!(c.tab(), Tab::Home);
    assert_eq!(c.focus(), Focus::Item(3), "focus is on Steam, the app played");
    assert_eq!(c.overlay_focus(), 0);
}

#[test]
fn the_overlay_does_not_open_without_a_stream() {
    let mut c = Core::new("en", 100);
    c.overlay_requested();
    assert!(!c.overlay_open());
    assert!(!c.luna_hidden());
}
