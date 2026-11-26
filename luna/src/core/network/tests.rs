//! Tests of the network domain: the boot check, the Wi-Fi list, connect and forget intents, and the results.

use super::{Opened, Status};
use crate::core::{Action, Connectivity, Core, Event, Focus, KeyKind, Mode, NetSnapshot, Network, Purpose, Request, Secret, Tab};

fn net(ssid: &str, secured: bool, saved: bool) -> Network {
    Network { ssid: ssid.into(), strength: 70, secured, saved }
}

fn snapshot(conn: Connectivity, networks: Vec<Network>) -> Event {
    Event::Network(NetSnapshot { connectivity: conn, wifi: true, networks, connected: None, link: None })
}

/// Settings with the Wi-Fi row (item 2) focused, the screen not open.
fn on_settings_wifi_row() -> Core {
    let mut c = Core::new("pt_BR", 100);
    c.apply(Action::TabNext);
    c.apply(Action::Down);
    c.apply(Action::Down);
    c.apply(Action::Down);
    assert_eq!(c.focus(), Focus::Item(2));
    c
}

/// Wi-Fi screen from Settings, with the given networks loaded.
fn wifi_with(networks: Vec<Network>) -> Core {
    let mut c = on_settings_wifi_row();
    c.apply_event(snapshot(Connectivity::Offline, networks));
    assert_eq!(c.apply(Action::Accept), vec![Request::WifiScan]);
    c
}

/// Moves the focus of the Wi-Fi screen to item `i`.
fn go_to(c: &mut Core, i: usize) {
    for _ in 0..20 {
        if c.net().focus() == i {
            return;
        }
        c.apply(if c.net().focus() < i { Action::Down } else { Action::Up });
    }
    panic!("item {i} not reached");
}

/// Types `text` on the open keyboard and confirms it with Start.
fn type_and_confirm(c: &mut Core, text: &str) -> Vec<Request> {
    c.type_text(text);
    c.apply(Action::Menu)
}

#[test]
fn boot_timeout_without_link_opens_the_wifi_screen_and_scans() {
    let mut c = Core::new("pt_BR", 100);
    c.apply_event(snapshot(Connectivity::Offline, vec![]));
    assert_eq!(c.apply_event(Event::BootNetworkTimeout), vec![Request::WifiScan]);
    assert_eq!(c.net().screen(), Some(Opened::Boot));
    assert_eq!(c.apply(Action::TabNext), Vec::new(), "the boot screen takes the controls");
    assert_eq!(c.tab(), Tab::Home);
}

#[test]
fn boot_timeout_with_a_link_opens_nothing() {
    let mut c = Core::new("pt_BR", 100);
    c.apply_event(snapshot(Connectivity::Limited, vec![]));
    assert!(c.apply_event(Event::BootNetworkTimeout).is_empty());
    assert_eq!(c.net().screen(), None);
}

#[test]
fn skipping_the_boot_screen_goes_home_and_does_not_come_back() {
    let mut c = Core::new("pt_BR", 100);
    c.apply_event(snapshot(Connectivity::Offline, vec![]));
    c.apply_event(Event::BootNetworkTimeout);
    c.apply(Action::Back);
    assert_eq!(c.net().screen(), None);
    c.apply_event(Event::BootNetworkTimeout);
    assert_eq!(c.net().screen(), None, "a skipped boot screen is not offered again");
}

#[test]
fn a_link_arriving_on_the_boot_screen_closes_it() {
    let mut c = Core::new("pt_BR", 100);
    c.apply_event(snapshot(Connectivity::Offline, vec![]));
    c.apply_event(Event::BootNetworkTimeout);
    c.apply_event(snapshot(Connectivity::Full, vec![]));
    assert_eq!(c.net().screen(), None);
}

#[test]
fn settings_row_opens_the_screen_and_back_returns_to_the_row() {
    let mut c = wifi_with(vec![net("Casa", true, false)]);
    assert_eq!(c.net().screen(), Some(Opened::Settings));
    c.apply(Action::Back);
    assert_eq!(c.net().screen(), None);
    assert_eq!(c.focus(), Focus::Item(2));
    assert_eq!(c.tab(), Tab::Settings);
}

#[test]
fn open_network_connects_without_a_password() {
    let mut c = wifi_with(vec![net("Cafe", false, false)]);
    let reqs = c.apply(Action::Accept);
    assert_eq!(reqs, vec![Request::WifiConnect { ssid: "Cafe".into(), password: None, hidden: false }]);
    assert_eq!(c.net().status(), Status::Connecting);
    assert!(c.apply(Action::Accept).is_empty(), "no second connect while one runs");
}

#[test]
fn secured_network_without_a_saved_profile_asks_for_the_password() {
    let mut c = wifi_with(vec![net("Casa", true, false)]);
    assert!(c.apply(Action::Accept).is_empty());
    let kb = c.keyboard().expect("password keyboard open");
    assert_eq!((kb.purpose(), kb.mode()), (Purpose::WifiPassword, Mode::Password));
    assert_eq!(c.net().screen(), Some(Opened::Settings), "the Wi-Fi screen stays behind the keyboard");
}

#[test]
fn a_short_password_is_refused_and_a_valid_one_connects() {
    let mut c = wifi_with(vec![net("Casa", true, false)]);
    c.apply(Action::Accept);
    assert!(type_and_confirm(&mut c, "1234567").is_empty());
    assert!(c.keyboard().expect("still open").invalid());
    c.type_text("8");
    let reqs = c.apply(Action::Menu);
    assert_eq!(
        reqs,
        vec![Request::WifiConnect { ssid: "Casa".into(), password: Some(Secret::new("12345678")), hidden: false }]
    );
    assert!(c.keyboard().is_none());
}

#[test]
fn a_saved_secured_network_connects_without_asking() {
    let mut c = wifi_with(vec![net("Casa", true, true)]);
    let reqs = c.apply(Action::Accept);
    assert_eq!(reqs, vec![Request::WifiConnect { ssid: "Casa".into(), password: None, hidden: false }]);
    assert!(c.keyboard().is_none());
}

#[test]
fn x_forgets_a_saved_network_only() {
    let mut c = wifi_with(vec![net("Casa", true, true), net("Vizinho", true, false)]);
    assert_eq!(c.apply(Action::Space), vec![Request::WifiForget { ssid: "Casa".into() }]);
    go_to(&mut c, 1);
    assert!(c.apply(Action::Space).is_empty(), "nothing saved to forget");
}

#[test]
fn hidden_network_asks_name_then_password_and_empty_password_is_open() {
    let mut c = wifi_with(vec![net("Casa", true, false)]);
    go_to(&mut c, 1);
    c.apply(Action::Accept);
    let kb = c.keyboard().expect("name keyboard open");
    assert_eq!((kb.purpose(), kb.mode()), (Purpose::WifiHidden, Mode::Text));
    assert!(type_and_confirm(&mut c, "Rede Oculta").is_empty());
    let kb = c.keyboard().expect("password keyboard open");
    assert_eq!((kb.purpose(), kb.mode()), (Purpose::WifiPassword, Mode::Password));
    let reqs = c.apply(Action::Menu);
    assert_eq!(
        reqs,
        vec![Request::WifiConnect { ssid: "Rede Oculta".into(), password: None, hidden: true }]
    );
}

#[test]
fn an_empty_hidden_name_is_refused() {
    let mut c = wifi_with(vec![]);
    c.apply(Action::Accept);
    assert!(type_and_confirm(&mut c, "").is_empty());
    assert!(c.keyboard().expect("still open").invalid());
    assert_eq!(c.keyboard().unwrap().purpose(), Purpose::WifiHidden);
}

#[test]
fn cancelling_the_password_drops_the_hidden_name() {
    let mut c = wifi_with(vec![]);
    c.apply(Action::Accept);
    type_and_confirm(&mut c, "Oculta");
    let cancel = c.keyboard().unwrap().keys().iter().position(|k| k.kind == KeyKind::Cancel).unwrap();
    for _ in 0..50 {
        let kb = c.keyboard().unwrap();
        if kb.focus() == cancel {
            break;
        }
        let (cur, target) = (kb.keys()[kb.focus()], kb.keys()[cancel]);
        c.apply(if cur.row != target.row {
            if target.row > cur.row { Action::Down } else { Action::Up }
        } else if target.col > cur.col {
            Action::Right
        } else {
            Action::Left
        });
    }
    c.apply(Action::Accept);
    assert!(c.keyboard().is_none());
    assert_eq!(c.net().screen(), Some(Opened::Settings));
    assert_eq!(c.net().status(), Status::Idle, "nothing was sent");
}

#[test]
fn result_marks_the_attempt_and_a_link_on_boot_closes_the_screen() {
    let mut c = Core::new("pt_BR", 100);
    c.apply_event(snapshot(Connectivity::Offline, vec![net("Casa", false, false)]));
    c.apply_event(Event::BootNetworkTimeout);
    c.apply(Action::Accept);
    assert_eq!(c.net().status(), Status::Connecting);
    c.apply_event(Event::WifiResult { ssid: "Casa".into(), connected: false });
    assert_eq!(c.net().status(), Status::Failed);
    assert_eq!(c.net().screen(), Some(Opened::Boot));
    c.apply_event(Event::WifiResult { ssid: "Casa".into(), connected: true });
    assert_eq!(c.net().status(), Status::Connected);
    assert_eq!(c.net().screen(), None, "a connected boot screen goes home");
}

#[test]
fn a_result_for_another_network_is_ignored() {
    let mut c = wifi_with(vec![net("Casa", false, false)]);
    c.apply(Action::Accept);
    c.apply_event(Event::WifiResult { ssid: "Outra".into(), connected: true });
    assert_eq!(c.net().status(), Status::Connecting);
}

#[test]
fn scan_again_asks_for_a_scan() {
    let mut c = wifi_with(vec![net("Casa", false, false)]);
    go_to(&mut c, 2);
    assert_eq!(c.apply(Action::Accept), vec![Request::WifiScan]);
}

#[test]
fn the_password_never_shows_in_a_request_debug() {
    let mut c = wifi_with(vec![net("Casa", true, false)]);
    c.apply(Action::Accept);
    c.type_text("minha-senha-secreta");
    let reqs = c.apply(Action::Menu);
    let shown = format!("{reqs:?}");
    assert!(!shown.contains("minha-senha-secreta"), "the password leaked into Debug: {shown}");
    assert!(shown.contains("Secret(***)"));
    assert_eq!(c.net().password_target(), Some("Casa"), "the keyboard subtitle names the network");
}
