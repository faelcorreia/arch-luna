//! The Network screen in the core: the views, the menus, the forms (checks and prefill), the connection test, and
//! the events of the owners. Pure; the owners are not called.

use super::form::{self, FormError, Values};
use crate::core::{
    Action, ActiveLink, Connectivity, Core, Event, Focus, IpConfig, LinkKind, NetField, NetSnapshot,
    Outcome, Purpose, Reason, Request, Tab,
};
use super::super::types::NetconfAction;
use super::View;
use std::net::Ipv4Addr;

fn link() -> ActiveLink {
    ActiveLink {
        kind: LinkKind::Wifi,
        name: "Casa 5G".into(),
        signal: Some(82),
        frequency_mhz: Some(5180),
        speed_mbps: Some(866),
        mac: "02:00:00:00:00:01".into(),
        address: Some((Ipv4Addr::new(192, 168, 0, 20), 24)),
        gateway: Some(Ipv4Addr::new(192, 168, 0, 1)),
        dns: vec![Ipv4Addr::new(192, 168, 0, 1)],
        ipv6: None,
        manual: false,
        manual_dns: false,
    }
}

/// Core on Settings, Network opened from its row (item 3), with a link and one known PC.
fn on_network() -> Core {
    let mut c = Core::new("pt_BR", 100);
    c.apply(Action::TabNext);
    c.apply(Action::Down);
    for _ in 0..3 {
        c.apply(Action::Down);
    }
    let snapshot = NetSnapshot { connectivity: Connectivity::Full, wifi: true, connected: Some("Casa 5G".into()), link: Some(link()), ..Default::default() };
    c.apply_event(Event::Network(snapshot));
    assert_eq!(c.apply(Action::Accept), vec![Request::RefreshNetwork], "Accept on row 3 opens the Network screen");
    c
}

fn with_host(mut c: Core) -> Core {
    c.apply_event(Event::Hosts(vec![crate::core::Host { name: "PC".into(), address: "192.168.0.50".into(), paired: true, online: true }]));
    c
}

fn accept_at(c: &mut Core, down: usize) -> Vec<Request> {
    for _ in 0..down {
        c.apply(Action::Down);
    }
    c.apply(Action::Accept)
}

#[test]
fn settings_row_3_is_the_network_screen_and_back_returns_to_it() {
    let mut c = on_network();
    assert!(c.netconf().is_open());
    assert_eq!(c.netconf().item_count(), 2, "details: Configure IP and Test connection");
    c.apply(Action::Back);
    assert!(!c.netconf().is_open());
    assert_eq!((c.tab(), c.focus()), (Tab::Settings, Focus::Item(3)));
}

#[test]
fn settings_has_four_items_and_the_wifi_row_still_opens_wifi() {
    let mut c = Core::new("pt_BR", 100);
    c.apply(Action::TabNext);
    c.apply(Action::Down);
    for _ in 0..3 {
        c.apply(Action::Down);
    }
    assert_eq!(c.focus(), Focus::Item(3));
    c.apply(Action::Up);
    assert_eq!(c.apply(Action::Accept), vec![Request::WifiScan]);
}

#[test]
fn menu_offers_automatic_manual_and_manual_dns() {
    let mut c = on_network();
    accept_at(&mut c, 0);
    assert_eq!(c.netconf().item_count(), 3);
    assert_eq!(c.netconf().focus(), 0);
    assert_eq!(accept_at(&mut c, 0), vec![Request::NetApply(IpConfig::Auto)], "Automatic goes back to DHCP");
    assert!(c.netconf().applying());
}

#[test]
fn manual_form_is_prefilled_from_the_link_and_opens_the_keyboard_on_a_field() {
    let mut c = on_network();
    accept_at(&mut c, 0);
    c.apply(Action::Down);
    assert!(c.apply(Action::Accept).is_empty());
    assert_eq!(c.netconf().values().address, "192.168.0.20");
    assert_eq!(c.netconf().values().prefix, "24");
    assert_eq!(c.netconf().values().gateway, "192.168.0.1");
    assert_eq!(c.netconf().values().dns1, "192.168.0.1");
    assert_eq!(c.netconf().values().dns2, "");
    assert_eq!(c.netconf().item_count(), 6, "five fields and Apply");
    // Accept on the first field opens the keyboard with its text in it.
    c.apply(Action::Accept);
    assert!(c.keyboard().is_some_and(|kb| kb.purpose() == Purpose::NetField(NetField::Address) && kb.text() == "192.168.0.20"));
    c.close_keyboard();
    assert_eq!(
        c.netconf_action(Action::Accept),
        NetconfAction::Type { field: NetField::Address, text: "192.168.0.20".into() }
    );
}

#[test]
fn a_valid_manual_form_sends_the_config_and_an_invalid_one_says_which_field() {
    let mut c = on_network();
    accept_at(&mut c, 0);
    c.apply(Action::Down);
    c.apply(Action::Accept);
    c.netconf_field_done(NetField::Gateway, "192.168.1.1");
    for _ in 0..5 {
        c.apply(Action::Down);
    }
    assert!(c.apply(Action::Accept).is_empty(), "the gateway outside the network blocks Apply");
    assert_eq!(c.netconf().error(), Some(FormError::GatewayOutside));
    assert!(!c.netconf().applying());
    c.netconf_field_done(NetField::Gateway, "192.168.0.1");
    c.netconf_field_done(NetField::Dns2, "8.8.8.8");
    let requests = c.apply(Action::Accept);
    assert_eq!(
        requests,
        vec![Request::NetApply(IpConfig::Manual {
            address: Ipv4Addr::new(192, 168, 0, 20),
            prefix: 24,
            gateway: Ipv4Addr::new(192, 168, 0, 1),
            dns: vec![Ipv4Addr::new(192, 168, 0, 1), Ipv4Addr::new(8, 8, 8, 8)],
        })]
    );
    assert!(c.netconf().applying());
}

#[test]
fn manual_dns_keeps_dhcp_and_only_asks_for_the_dns_fields() {
    let mut c = on_network();
    accept_at(&mut c, 0);
    c.apply(Action::Down);
    c.apply(Action::Down);
    c.apply(Action::Accept);
    assert_eq!(c.netconf().item_count(), 3, "DNS 1, DNS 2 and Apply");
    c.netconf_field_done(NetField::Dns1, "1.1.1.1");
    c.apply(Action::Down);
    c.apply(Action::Down);
    assert_eq!(c.apply(Action::Accept), vec![Request::NetApply(IpConfig::ManualDns { dns: vec![Ipv4Addr::new(1, 1, 1, 1)] })]);
}

#[test]
fn a_filled_dns_that_is_not_ipv4_blocks_apply() {
    let mut c = on_network();
    accept_at(&mut c, 0);
    c.apply(Action::Down);
    c.apply(Action::Down);
    c.apply(Action::Accept);
    c.netconf_field_done(NetField::Dns1, "8.8.8");
    c.apply(Action::Down);
    c.apply(Action::Down);
    assert!(c.apply(Action::Accept).is_empty());
    assert_eq!(c.netconf().error(), Some(FormError::Dns));
}

#[test]
fn applied_goes_to_details_and_a_refused_apply_stays_on_the_form() {
    let mut c = on_network();
    accept_at(&mut c, 0);
    accept_at(&mut c, 0);
    assert!(c.netconf().applying());
    c.apply_event(Event::NetApplied { ok: false });
    assert_eq!(c.netconf().view(), View::Menu, "a refused Automatic stays on the menu");
    assert_eq!(c.netconf().apply_result(), Some(false));
    accept_at(&mut c, 0);
    c.apply_event(Event::NetApplied { ok: true });
    assert_eq!(c.netconf().view(), View::Details);
    assert_eq!(c.netconf().apply_result(), Some(true));
}

#[test]
fn test_connection_sends_gateway_and_the_known_pc_and_shows_four_lines() {
    let mut c = with_host(on_network());
    let requests = accept_at(&mut c, 1);
    assert_eq!(
        requests,
        vec![Request::NetProbe { gateway: Some(Ipv4Addr::new(192, 168, 0, 1)), host: Some("192.168.0.50".into()) }]
    );
    assert!(c.netconf().testing());
    c.apply_event(Event::NetProbes {
        gateway: Outcome::Ok { ms: None },
        dns: Outcome::Failed(Reason::NotResolved),
        host: Outcome::Ok { ms: Some(4) },
    });
    assert!(!c.netconf().testing());
    let lines = c.netconf().lines();
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[0].1, Outcome::Ok { ms: None });
    assert_eq!(lines[1].1, Outcome::Failed(Reason::NotResolved));
    assert_eq!(lines[2].1, Outcome::Ok { ms: None }, "Internet from NetworkManager (Full)");
    assert_eq!(lines[3].1, Outcome::Ok { ms: Some(4) });
}

#[test]
fn the_test_without_a_pc_or_a_gateway_skips_those_lines() {
    let mut c = on_network();
    c.apply(Action::Down);
    let requests = c.apply(Action::Accept);
    assert_eq!(requests, vec![Request::NetProbe { gateway: Some(Ipv4Addr::new(192, 168, 0, 1)), host: None }]);
    c.apply_event(Event::NetProbes { gateway: Outcome::Skipped, dns: Outcome::Skipped, host: Outcome::Skipped });
    assert_eq!(c.netconf().lines()[3].1, Outcome::Skipped);
}

#[test]
fn internet_line_follows_networkmanager() {
    use crate::core::Connectivity as C;
    assert_eq!(super::internet_outcome(C::Full), Outcome::Ok { ms: None });
    assert_eq!(super::internet_outcome(C::Limited), Outcome::Failed(Reason::NoInternet));
    assert_eq!(super::internet_outcome(C::Portal), Outcome::Failed(Reason::Portal));
    assert_eq!(super::internet_outcome(C::Offline), Outcome::Failed(Reason::Offline));
    assert_eq!(super::internet_outcome(C::Unknown), Outcome::Failed(Reason::Offline));
}

#[test]
fn back_from_the_test_returns_to_the_details_on_test_connection() {
    let mut c = with_host(on_network());
    accept_at(&mut c, 1);
    c.apply(Action::Back);
    assert!(c.netconf().is_open());
    assert_eq!((c.netconf().view(), c.netconf().focus()), (View::Details, 1), "back to the details, on Test connection");
}

#[test]
fn the_form_validation_is_pure() {
    let mut v = Values { address: "10.0.0.5".into(), prefix: "24".into(), gateway: "10.0.0.1".into(), ..Values::default() };
    assert!(form::manual(&v).is_ok());
    v.prefix = "7".into();
    assert_eq!(form::manual(&v), Err(FormError::Prefix));
    v.prefix = "31".into();
    assert_eq!(form::manual(&v), Err(FormError::Prefix));
    v.prefix = "24".into();
    v.address = "10.0.0.256".into();
    assert_eq!(form::manual(&v), Err(FormError::Address));
    v.address = "0.0.0.0".into();
    assert_eq!(form::manual(&v), Err(FormError::Address));
    v.address = "10.0.0.5".into();
    v.gateway = "10.0.0.5".into();
    assert_eq!(form::manual(&v), Err(FormError::GatewayOutside), "gateway is not the address itself");
    v.gateway = "".into();
    assert_eq!(form::manual(&v), Err(FormError::Gateway));
}

#[test]
fn the_network_mask_decides_what_is_the_same_network() {
    assert!(form::same_network(Ipv4Addr::new(10, 0, 0, 5), Ipv4Addr::new(10, 0, 0, 1), 24));
    assert!(!form::same_network(Ipv4Addr::new(10, 0, 0, 5), Ipv4Addr::new(10, 0, 1, 1), 24));
    assert!(form::same_network(Ipv4Addr::new(10, 0, 0, 5), Ipv4Addr::new(10, 0, 1, 1), 16));
    assert!(form::same_network(Ipv4Addr::new(10, 0, 0, 5), Ipv4Addr::new(10, 200, 0, 1), 8));
    assert!(!form::same_network(Ipv4Addr::new(10, 0, 0, 5), Ipv4Addr::new(11, 0, 0, 1), 8));
}

#[test]
fn dns_fields_allow_none_and_two_entries_only_when_ipv4() {
    let v = Values::default();
    assert_eq!(form::manual_dns(&v), Ok(IpConfig::ManualDns { dns: vec![] }));
    let v = Values { dns1: "1.1.1.1".into(), dns2: "9.9.9.9".into(), ..Values::default() };
    assert_eq!(
        form::manual_dns(&v),
        Ok(IpConfig::ManualDns { dns: vec![Ipv4Addr::new(1, 1, 1, 1), Ipv4Addr::new(9, 9, 9, 9)] })
    );
    let v = Values { dns1: "dns.exemplo".into(), ..Values::default() };
    assert_eq!(form::manual_dns(&v), Err(FormError::Dns));
}
