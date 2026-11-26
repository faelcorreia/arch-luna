//! The IP side of the fake NetworkManager (test only, served by `network/fake.rs`): a saved profile that takes
//! `Update`, the connection in use (its profile and its IPv4 config). A manual `ipv4` section is what the profile
//! says; anything else is the DHCP lease the fake hands out (192.168.0.20/24, gateway .1, DNS .1).

use super::{path_of, psk_of, Shared, PROFILE_PREFIX, SLOTS};
use std::collections::HashMap;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

pub const IP4_PREFIX: &str = "/org/freedesktop/NetworkManager/IP4Config/";
const DHCP_ADDRESS: &str = "192.168.0.20";
const DHCP_GATEWAY: &str = "192.168.0.1";

type Dict = HashMap<String, OwnedValue>;
type Settings = HashMap<String, HashMap<String, OwnedValue>>;

pub struct SavedConn {
    pub state: Shared,
    pub slot: usize,
}

#[zbus::interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
impl SavedConn {
    fn get_settings(&self) -> zbus::fdo::Result<Settings> {
        let state = self.state.lock().map_err(|_| zbus::fdo::Error::Failed("lock".into()))?;
        state.profiles[self.slot]
            .as_ref()
            .map(|p| p.dict.clone())
            .ok_or_else(|| zbus::fdo::Error::Failed("no profile".into()))
    }

    /// Replaces the settings. Like NetworkManager, the password is a secret kept apart from the settings: an update
    /// that does not carry it drops it, and the next activation of a secured network fails.
    fn update(&self, properties: Settings) -> zbus::fdo::Result<()> {
        let mut state = self.state.lock().map_err(|_| zbus::fdo::Error::Failed("lock".into()))?;
        let profile = state.profiles[self.slot].as_mut().ok_or_else(|| zbus::fdo::Error::Failed("no profile".into()))?;
        profile.psk = psk_of(&properties);
        profile.dict = properties;
        Ok(())
    }

    /// The secrets of a setting: the password, when the profile has one. No secret otherwise (an error, as an open
    /// network or an agent-owned secret answers).
    fn get_secrets(&self, setting_name: String) -> zbus::fdo::Result<Settings> {
        let state = self.state.lock().map_err(|_| zbus::fdo::Error::Failed("lock".into()))?;
        let psk = state.profiles[self.slot].as_ref().and_then(|p| p.psk.clone());
        match (setting_name.as_str(), psk) {
            ("802-11-wireless-security", Some(psk)) => Ok(HashMap::from([(
                setting_name,
                HashMap::from([("psk".to_string(), owned(psk.as_str()))]),
            )])),
            _ => Err(zbus::fdo::Error::Failed("no secrets".into())),
        }
    }

    fn delete(&self) -> zbus::fdo::Result<()> {
        let mut state = self.state.lock().map_err(|_| zbus::fdo::Error::Failed("lock".into()))?;
        state.profiles[self.slot] = None;
        Ok(())
    }
}

pub struct ActiveConn {
    pub state: Shared,
    pub slot: usize,
}

impl ActiveConn {
    /// The SSID of this active connection, if it is one.
    fn ssid(&self) -> Option<String> {
        self.state.lock().ok()?.active[self.slot].as_ref().map(|(s, _)| s.clone())
    }
}

#[zbus::interface(name = "org.freedesktop.NetworkManager.Connection.Active")]
impl ActiveConn {
    #[zbus(property)]
    fn state(&self) -> u32 {
        match self.state.lock().ok().and_then(|s| s.active[self.slot].clone()) {
            Some((_, true)) => 2,
            Some((_, false)) => 4,
            None => 4,
        }
    }

    #[zbus(property)]
    fn connection(&self) -> OwnedObjectPath {
        let Some(ssid) = self.ssid() else { return root_path() };
        let Ok(state) = self.state.lock() else { return root_path() };
        let slot = (0..SLOTS).find(|s| state.profiles[*s].as_ref().is_some_and(|p| p.ssid == ssid));
        match slot {
            Some(s) => path_of(PROFILE_PREFIX, s),
            None => root_path(),
        }
    }

    #[zbus(property)]
    fn devices(&self) -> Vec<OwnedObjectPath> {
        vec![path_of("/org/freedesktop/NetworkManager/Devices/", 0)]
    }

    #[zbus(property)]
    fn ip4_config(&self) -> OwnedObjectPath {
        path_of(IP4_PREFIX, self.slot)
    }

    #[zbus(property)]
    fn ip6_config(&self) -> OwnedObjectPath {
        root_path()
    }
}

pub struct Ip4 {
    pub state: Shared,
    pub slot: usize,
}

impl Ip4 {
    /// The `ipv4` section of the profile in use (empty when there is none).
    fn section(&self) -> Dict {
        let Ok(state) = self.state.lock() else { return Dict::new() };
        let Some((ssid, _)) = state.active[self.slot].clone() else { return Dict::new() };
        state
            .profiles
            .iter()
            .flatten()
            .find(|p| p.ssid == ssid)
            .and_then(|p| p.dict.get("ipv4").cloned())
            .unwrap_or_default()
    }

    fn manual(section: &Dict) -> bool {
        text(section, "method").as_deref() == Some("manual")
    }
}

#[zbus::interface(name = "org.freedesktop.NetworkManager.IP4Config")]
impl Ip4 {
    #[zbus(property)]
    fn address_data(&self) -> Vec<Dict> {
        let section = self.section();
        if Ip4::manual(&section) {
            if let Some(list) = section.get("address-data").and_then(|v| v.try_clone().ok()) {
                if let Ok(list) = Vec::<Dict>::try_from(list) {
                    return list;
                }
            }
        }
        vec![HashMap::from([
            ("address".to_string(), owned(DHCP_ADDRESS)),
            ("prefix".to_string(), owned(24u32)),
        ])]
    }

    #[zbus(property)]
    fn gateway(&self) -> String {
        let section = self.section();
        match Ip4::manual(&section) {
            true => text(&section, "gateway").unwrap_or_default(),
            false => DHCP_GATEWAY.into(),
        }
    }

    #[zbus(property)]
    fn nameserver_data(&self) -> Vec<Dict> {
        let section = self.section();
        let dns: Vec<u32> = section
            .get("dns")
            .and_then(|v| v.try_clone().ok())
            .and_then(|v| Vec::<u32>::try_from(v).ok())
            .unwrap_or_default();
        let servers: Vec<String> = if dns.is_empty() {
            vec![DHCP_GATEWAY.into()]
        } else {
            dns.iter().map(|n| std::net::Ipv4Addr::from(n.to_ne_bytes()).to_string()).collect()
        };
        servers.into_iter().map(|a| HashMap::from([("address".to_string(), owned(a))])).collect()
    }
}

/// The settings of a saved Wi-Fi profile as NetworkManager lays them out (no secrets): type, name, SSID, DHCP.
pub fn profile_dict(ssid: &str) -> Settings {
    let connection = HashMap::from([
        ("id".to_string(), owned(ssid)),
        ("type".to_string(), owned("802-11-wireless")),
    ]);
    let wireless = HashMap::from([("ssid".to_string(), owned(ssid.as_bytes().to_vec()))]);
    let ipv4 = HashMap::from([("method".to_string(), owned("auto"))]);
    HashMap::from([
        ("connection".to_string(), connection),
        ("802-11-wireless".to_string(), wireless),
        ("ipv4".to_string(), ipv4),
    ])
}

fn root_path() -> OwnedObjectPath {
    OwnedObjectPath::try_from("/").expect("valid path")
}

fn text(section: &Dict, key: &str) -> Option<String> {
    String::try_from(section.get(key)?.try_clone().ok()?).ok()
}

fn owned<'a>(value: impl Into<Value<'a>>) -> OwnedValue {
    OwnedValue::try_from(value.into()).expect("plain value")
}
