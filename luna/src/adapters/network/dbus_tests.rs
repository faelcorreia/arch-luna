//! D-Bus tests of the owner against the fake NetworkManager (`network/fake.rs`). Run under `dbus-run-session`.

use super::fake::{add_many, seeded, serve, Attempt, Shared, FAKE_PSK, SERIAL};
use super::nm::Dbus;
use super::Settings as OwnerSettings;
use crate::adapters::network::Nm;
use crate::core::{Connectivity, IpConfig, LinkKind, NetSnapshot, Request, Secret};
use std::net::Ipv4Addr;
use std::sync::mpsc;
use std::sync::MutexGuard;
use std::time::Duration;
use zbus::blocking::Connection;

#[cfg(test)]
mod tests {
    use super::*;

    const WAIT: Duration = Duration::from_secs(2);

    /// Serial lock, fake on the session bus (run under `dbus-run-session`), and the owner's D-Bus side on the client.
    fn setup(state: Shared) -> (MutexGuard<'static, ()>, Connection, Dbus) {
        let guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let server = serve(state).expect("fake NetworkManager on the session bus (run under dbus-run-session)");
        let client = Connection::session().expect("session bus");
        (guard, server, Dbus::on(client))
    }

    fn snapshot(dbus: &mut Dbus) -> NetSnapshot {
        dbus.snapshot().expect("snapshot")
    }

    #[test]
    fn lists_open_and_psk_networks_and_hides_enterprise() {
        let (_guard, _server, mut dbus) = setup(seeded());
        let s = snapshot(&mut dbus);
        assert!(s.wifi);
        assert_eq!(s.connectivity, Connectivity::Offline);
        let names: Vec<(&str, u8, bool)> = s.networks.iter().map(|n| (n.ssid.as_str(), n.strength, n.secured)).collect();
        assert_eq!(
            names,
            vec![("Casa 5G", 82, true), ("Escritorio", 64, true), ("Wifi6", 60, true), ("Cafe Livre", 45, false)]
        );
        assert_eq!(s.connected, None);
    }

    #[test]
    fn psk_connect_sends_the_password_in_the_dictionary_and_links() {
        let state = seeded();
        let (_guard, _server, mut dbus) = setup(state.clone());
        assert_eq!(dbus.connect("Casa 5G", Some(&Secret::new(FAKE_PSK)), false, WAIT), Ok(true));
        let attempts = state.lock().unwrap().attempts.clone();
        assert_eq!(attempts, vec![Attempt { ssid: "Casa 5G".into(), psk: Some(FAKE_PSK.into()), hidden: false, key_mgmt: "wpa-psk".into() }]);
        let s = snapshot(&mut dbus);
        assert_eq!(s.connected.as_deref(), Some("Casa 5G"));
        assert_eq!(s.connectivity, Connectivity::Full);
        assert!(s.networks.iter().any(|n| n.ssid == "Casa 5G" && n.saved));
    }

    #[test]
    fn sae_only_network_connects_with_key_mgmt_sae() {
        let state = seeded();
        let (_guard, _server, mut dbus) = setup(state.clone());
        assert_eq!(dbus.connect("Wifi6", Some(&Secret::new(FAKE_PSK)), false, WAIT), Ok(true));
        assert_eq!(state.lock().unwrap().attempts[0].key_mgmt, "sae");
    }

    #[test]
    fn wrong_password_fails_and_the_profile_is_not_kept() {
        let state = seeded();
        let (_guard, _server, mut dbus) = setup(state.clone());
        assert_eq!(dbus.connect("Escritorio", Some(&Secret::new("senha-errada")), false, WAIT), Ok(false));
        let s = snapshot(&mut dbus);
        assert_eq!(s.connected, None);
        assert!(s.networks.iter().all(|n| !n.saved), "the failed profile is removed");
        assert_eq!(state.lock().unwrap().attempts.len(), 1);
    }

    #[test]
    fn open_network_connects_without_a_password() {
        let (_guard, _server, mut dbus) = setup(seeded());
        assert_eq!(dbus.connect("Cafe Livre", None, false, WAIT), Ok(true));
        assert_eq!(snapshot(&mut dbus).connected.as_deref(), Some("Cafe Livre"));
    }

    #[test]
    fn hidden_name_is_sent_with_the_hidden_flag() {
        let state = seeded();
        let (_guard, _server, mut dbus) = setup(state.clone());
        assert_eq!(dbus.connect("Rede Oculta", Some(&Secret::new(FAKE_PSK)), true, WAIT), Ok(true));
        let attempt = state.lock().unwrap().attempts[0].clone();
        assert_eq!(attempt, Attempt { ssid: "Rede Oculta".into(), psk: Some(FAKE_PSK.into()), hidden: true, key_mgmt: "wpa-psk".into() });
    }

    #[test]
    fn a_saved_profile_connects_without_asking_and_forget_removes_it() {
        let state = seeded();
        let (_guard, _server, mut dbus) = setup(state.clone());
        assert_eq!(dbus.connect("Casa 5G", Some(&Secret::new(FAKE_PSK)), false, WAIT), Ok(true));
        assert_eq!(dbus.connect("Casa 5G", None, false, WAIT), Ok(true));
        assert_eq!(state.lock().unwrap().attempts.len(), 1, "the saved profile is activated, not added again");
        dbus.forget("Casa 5G").expect("forget");
        assert!(snapshot(&mut dbus).networks.iter().all(|n| !n.saved));
    }

    /// The saved profiles of one network in the fake.
    fn saved_profiles(state: &Shared, ssid: &str) -> usize {
        state.lock().unwrap().profiles.iter().flatten().filter(|p| p.ssid == ssid).count()
    }

    /// A new password for a saved network updates its profile (the network keeps one), and a wrong password does not
    /// replace the one that worked: the profile goes back to it.
    #[test]
    fn a_new_password_for_a_saved_network_updates_its_profile_and_a_wrong_one_is_undone() {
        let state = seeded();
        let (_guard, _server, mut dbus) = setup(state.clone());
        assert_eq!(dbus.connect("Casa 5G", Some(&Secret::new(FAKE_PSK)), false, WAIT), Ok(true));
        assert_eq!(saved_profiles(&state, "Casa 5G"), 1);
        assert_eq!(dbus.connect("Casa 5G", Some(&Secret::new("senha-errada")), false, WAIT), Ok(false));
        assert_eq!(saved_profiles(&state, "Casa 5G"), 1, "no second profile for the network");
        assert_eq!(dbus.connect("Casa 5G", None, false, WAIT), Ok(true), "the password that worked is still saved");
        assert_eq!(dbus.connect("Casa 5G", Some(&Secret::new(FAKE_PSK)), false, WAIT), Ok(true));
        assert_eq!(saved_profiles(&state, "Casa 5G"), 1, "the update keeps one profile");
    }

    #[test]
    fn scan_reaches_the_device() {
        let state = seeded();
        let (_guard, _server, mut dbus) = setup(state.clone());
        dbus.scan().expect("scan");
        assert_eq!(state.lock().unwrap().scans, 1);
    }

    #[test]
    fn owner_answers_a_connect_with_result_config_and_read() {
        let state = seeded();
        let (_guard, _server, dbus) = setup(state.clone());
        let mut nm: Box<dyn Nm> = Box::new(dbus);
        let (req_tx, req_rx) = mpsc::channel();
        let (ev_tx, ev_rx) = mpsc::channel();
        req_tx
            .send(Request::WifiConnect { ssid: "Casa 5G".into(), password: Some(Secret::new(FAKE_PSK)), hidden: false })
            .unwrap();
        drop(req_tx);
        let settings = OwnerSettings { boot_wait: Duration::ZERO };
        super::super::serve(&settings, nm.as_mut(), &req_rx, &ev_tx);
        drop(ev_tx);
        let events: Vec<_> = ev_rx.iter().collect();
        assert!(matches!(events[0], crate::core::Event::Network(_)), "first read at start");
        assert_eq!(events[1], crate::core::Event::WifiResult { ssid: "Casa 5G".into(), connected: true });
        assert_eq!(events[2], crate::core::Event::ConfigDirty);
        assert!(matches!(&events[3], crate::core::Event::Network(s) if s.connected.as_deref() == Some("Casa 5G")));
        assert_eq!(events.len(), 4);
    }

    fn connect_casa(dbus: &mut Dbus) {
        assert_eq!(dbus.connect("Casa 5G", Some(&Secret::new(FAKE_PSK)), false, WAIT), Ok(true));
    }

    #[test]
    fn details_read_the_wifi_link_in_use() {
        let (_guard, _server, mut dbus) = setup(seeded());
        connect_casa(&mut dbus);
        let link = snapshot(&mut dbus).link.expect("a link");
        assert_eq!(link.kind, LinkKind::Wifi);
        assert_eq!(link.name, "Casa 5G");
        assert_eq!((link.signal, link.frequency_mhz, link.speed_mbps), (Some(82), Some(5180), Some(866)));
        assert_eq!(link.mac, "02:00:00:00:00:01");
        assert_eq!(link.address, Some((Ipv4Addr::new(192, 168, 0, 20), 24)));
        assert_eq!(link.gateway, Some(Ipv4Addr::new(192, 168, 0, 1)));
        assert_eq!(link.dns, vec![Ipv4Addr::new(192, 168, 0, 1)]);
        assert!(!link.manual && !link.manual_dns, "DHCP by default");
    }

    #[test]
    fn no_link_while_offline() {
        let (_guard, _server, mut dbus) = setup(seeded());
        assert_eq!(snapshot(&mut dbus).link, None);
    }

    #[test]
    fn a_manual_ip_is_saved_activated_again_and_keeps_the_password() {
        let state = seeded();
        let (_guard, _server, mut dbus) = setup(state.clone());
        connect_casa(&mut dbus);
        let manual = IpConfig::Manual {
            address: Ipv4Addr::new(192, 168, 0, 30),
            prefix: 24,
            gateway: Ipv4Addr::new(192, 168, 0, 1),
            dns: vec![Ipv4Addr::new(1, 1, 1, 1), Ipv4Addr::new(8, 8, 8, 8)],
        };
        assert_eq!(dbus.apply_ip(&manual, WAIT), Ok(true));
        let link = snapshot(&mut dbus).link.expect("a link after the change");
        assert_eq!(link.address, Some((Ipv4Addr::new(192, 168, 0, 30), 24)));
        assert_eq!(link.dns, vec![Ipv4Addr::new(1, 1, 1, 1), Ipv4Addr::new(8, 8, 8, 8)]);
        assert!(link.manual && link.manual_dns);
        let s = state.lock().unwrap();
        assert!(s.profiles.iter().flatten().any(|p| p.ssid == "Casa 5G" && p.psk.as_deref() == Some(FAKE_PSK)));
        assert_eq!(s.active.iter().flatten().filter(|(ssid, ok)| ssid == "Casa 5G" && *ok).count(), 1, "one active connection");
    }

    #[test]
    fn an_open_network_applies_without_secrets() {
        let (_guard, _server, mut dbus) = setup(seeded());
        assert_eq!(dbus.connect("Cafe Livre", None, false, WAIT), Ok(true));
        let manual = IpConfig::Manual {
            address: Ipv4Addr::new(192, 168, 0, 30),
            prefix: 24,
            gateway: Ipv4Addr::new(192, 168, 0, 1),
            dns: vec![],
        };
        assert_eq!(dbus.apply_ip(&manual, WAIT), Ok(true), "GetSecrets has nothing: the change goes on");
        assert_eq!(snapshot(&mut dbus).link.expect("a link").address, Some((Ipv4Addr::new(192, 168, 0, 30), 24)));
    }

    #[test]
    fn manual_dns_keeps_the_dhcp_address() {
        let (_guard, _server, mut dbus) = setup(seeded());
        connect_casa(&mut dbus);
        assert_eq!(dbus.apply_ip(&IpConfig::ManualDns { dns: vec![Ipv4Addr::new(9, 9, 9, 9)] }, WAIT), Ok(true));
        let link = snapshot(&mut dbus).link.expect("a link");
        assert_eq!(link.address, Some((Ipv4Addr::new(192, 168, 0, 20), 24)), "still DHCP");
        assert_eq!(link.dns, vec![Ipv4Addr::new(9, 9, 9, 9)]);
        assert!(!link.manual && link.manual_dns);
    }

    #[test]
    fn back_to_automatic_drops_the_fixed_values() {
        let (_guard, _server, mut dbus) = setup(seeded());
        connect_casa(&mut dbus);
        let manual = IpConfig::Manual {
            address: Ipv4Addr::new(192, 168, 0, 30),
            prefix: 24,
            gateway: Ipv4Addr::new(192, 168, 0, 1),
            dns: vec![Ipv4Addr::new(1, 1, 1, 1)],
        };
        assert_eq!(dbus.apply_ip(&manual, WAIT), Ok(true));
        assert_eq!(dbus.apply_ip(&IpConfig::Auto, WAIT), Ok(true));
        let link = snapshot(&mut dbus).link.expect("a link");
        assert_eq!(link.address, Some((Ipv4Addr::new(192, 168, 0, 20), 24)));
        assert_eq!(link.dns, vec![Ipv4Addr::new(192, 168, 0, 1)]);
        assert!(!link.manual && !link.manual_dns);
    }

    #[test]
    fn an_ip_change_without_a_connection_is_an_error() {
        let (_guard, _server, dbus) = setup(seeded());
        assert!(dbus.apply_ip(&IpConfig::Auto, WAIT).is_err());
    }
}

/// Keeps the fake up for the screenshots (`scripts/shot.sh` with `SHOT_NET=fake`). Ignored by default.
/// `FAKE_NM_SECONDS` (default 600) bounds it; `FAKE_NM_ONLINE=1` starts connected to "Casa 5G".
#[test]
#[ignore]
fn serve_for_screenshots() {
    let state = seeded();
    if std::env::var_os("FAKE_NM_ONLINE").is_some() {
        super::fake::online(&state);
    }
    if std::env::var_os("FAKE_NM_MANY").is_some() {
        add_many(&state);
    }
    let _server = serve(state).expect("fake NetworkManager on the session bus");
    let secs: u64 = std::env::var("FAKE_NM_SECONDS").ok().and_then(|v| v.parse().ok()).unwrap_or(600);
    std::thread::sleep(Duration::from_secs(secs));
}
