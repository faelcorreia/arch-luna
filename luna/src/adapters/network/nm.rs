//! NetworkManager over D-Bus (zbus, blocking): the `Nm` the owner uses. The password goes only into the settings
//! dictionary of `AddAndActivateConnection`: never in argv, env, a file or a log line. Pure rules (which access
//! points are offered, connectivity, the settings dictionary) are plain functions at the bottom.

use super::proxies::*;
use super::Nm;
use crate::core::{Connectivity, IpConfig, NetSnapshot, Network, Request, Secret};
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;
use zbus::blocking::Connection;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

const NM: &str = "org.freedesktop.NetworkManager";
const SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
/// NM_DEVICE_TYPE_WIFI.
const DEVICE_TYPE_WIFI: u32 = 2;
/// NM_ACTIVE_CONNECTION_STATE_ACTIVATED and _DEACTIVATED.
const ACTIVE_ACTIVATED: u32 = 2;
const ACTIVE_DEACTIVATED: u32 = 4;
/// NM_802_11_AP_FLAGS_PRIVACY, and the key management bits of WPA/RSN flags (PSK, 802.1X, SAE).
const AP_FLAG_PRIVACY: u32 = 0x1;
const KEY_PSK: u32 = 0x100;
const KEY_8021X: u32 = 0x200;
const KEY_SAE: u32 = 0x400;
const WIRELESS_TYPE: &str = "802-11-wireless";
const POLL: Duration = Duration::from_millis(250);

/// NetworkManager on the system bus (`DBUS_SYSTEM_BUS_ADDRESS` is honored, so the dev container can point it at a
/// fake). The signal thread turns NetworkManager's signals into `RefreshNetwork`.
pub struct Dbus {
    pub(super) conn: Connection,
}

impl Dbus {
    pub fn system(wake: Sender<Request>) -> Result<Dbus, String> {
        let conn = Connection::system().map_err(|e| format!("system bus: {e}"))?;
        watch(conn.clone(), wake);
        Ok(Dbus { conn })
    }

    /// A connection already open (tests use a session bus with the fake).
    #[cfg(test)]
    pub fn on(conn: Connection) -> Dbus {
        Dbus { conn }
    }

    pub(super) fn manager(&self) -> Result<ManagerProxyBlocking<'_>, String> {
        ManagerProxyBlocking::new(&self.conn).map_err(err)
    }

    /// The first Wi-Fi device, if there is one.
    fn wifi_device(&self) -> Result<Option<OwnedObjectPath>, String> {
        for dev in self.manager()?.get_devices().map_err(err)? {
            let proxy = DeviceProxyBlocking::builder(&self.conn).path(dev.clone()).map_err(err)?.build().map_err(err)?;
            if proxy.device_type().map_err(err)? == DEVICE_TYPE_WIFI {
                return Ok(Some(dev));
            }
        }
        Ok(None)
    }

    /// The WPA and RSN key flags of the access point with this SSID (0 when it is not in range, e.g. hidden).
    fn ap_keys(&self, ssid: &str) -> Result<u32, String> {
        let Some(dev) = self.wifi_device()? else { return Ok(0) };
        for ap in self.wireless(&dev)?.get_access_points().map_err(err)? {
            let ap = AccessPointProxyBlocking::builder(&self.conn).path(ap).map_err(err)?.build().map_err(err)?;
            if ap.ssid().map_err(err)? == ssid.as_bytes() {
                return Ok(ap.wpa_flags().map_err(err)? | ap.rsn_flags().map_err(err)?);
            }
        }
        Ok(0)
    }

    pub(super) fn wireless(&self, dev: &OwnedObjectPath) -> Result<WirelessProxyBlocking<'_>, String> {
        WirelessProxyBlocking::builder(&self.conn).path(dev.clone()).map_err(err)?.build().map_err(err)
    }

    /// Every saved profile of a Wi-Fi network: its path and SSID.
    fn profiles(&self) -> Result<Vec<(OwnedObjectPath, String)>, String> {
        let settings = SettingsProxyBlocking::builder(&self.conn).path(SETTINGS_PATH).map_err(err)?.build().map_err(err)?;
        let mut out = Vec::new();
        for path in settings.list_connections().map_err(err)? {
            let proxy = SavedConnectionProxyBlocking::builder(&self.conn).path(path.clone()).map_err(err)?.build().map_err(err)?;
            let dict = proxy.get_settings().map_err(err)?;
            if let Some(ssid) = profile_ssid(&dict) {
                out.push((path, ssid));
            }
        }
        Ok(out)
    }

    /// Waits until the connection is activated (true) or deactivated (false), for at most `wait`.
    pub(super) fn wait_active(&self, path: &OwnedObjectPath, wait: Duration) -> Result<bool, String> {
        let proxy = ActiveConnectionProxyBlocking::builder(&self.conn).path(path.clone()).map_err(err)?.build().map_err(err)?;
        let polls = (wait.as_millis() / POLL.as_millis()).max(1);
        for _ in 0..polls {
            match proxy.state().map_err(err)? {
                ACTIVE_ACTIVATED => return Ok(true),
                ACTIVE_DEACTIVATED => return Ok(false),
                _ => thread::sleep(POLL),
            }
        }
        Ok(false)
    }
}

impl Nm for Dbus {
    fn snapshot(&mut self) -> Result<NetSnapshot, String> {
        let manager = self.manager()?;
        let connectivity = connectivity(manager.connectivity().map_err(err)?, manager.state().map_err(err)?);
        // The connection in use is read on its own: a link that cannot be read is no link for the screen, not an error.
        let link = self.active_link().unwrap_or_else(|e| {
            eprintln!("luna: network details: {e}");
            None
        });
        let Some(dev) = self.wifi_device()? else {
            return Ok(NetSnapshot { connectivity, link, ..NetSnapshot::default() });
        };
        let wireless = self.wireless(&dev)?;
        let saved: Vec<String> = self.profiles()?.into_iter().map(|(_, ssid)| ssid).collect();
        let mut found = Vec::new();
        for ap in wireless.get_access_points().map_err(err)? {
            let ap = AccessPointProxyBlocking::builder(&self.conn).path(ap).map_err(err)?.build().map_err(err)?;
            let ssid = ap.ssid().map_err(err)?;
            let flags = (ap.flags().map_err(err)?, ap.wpa_flags().map_err(err)?, ap.rsn_flags().map_err(err)?);
            let strength = ap.strength().map_err(err)?;
            if let Some(mut net) = offered(&ssid, strength, flags) {
                net.saved = saved.contains(&net.ssid);
                found.push(net);
            }
        }
        let connected = match wireless.active_access_point().map_err(err)? {
            path if path.as_str() == "/" => None,
            path => {
                let ap = AccessPointProxyBlocking::builder(&self.conn).path(path).map_err(err)?.build().map_err(err)?;
                Some(String::from_utf8_lossy(&ap.ssid().map_err(err)?).into_owned())
            }
        };
        Ok(NetSnapshot { connectivity, wifi: true, networks: sorted(found), connected, link })
    }

    fn scan(&mut self) -> Result<(), String> {
        let Some(dev) = self.wifi_device()? else { return Err("no Wi-Fi adapter".into()) };
        self.wireless(&dev)?.request_scan(HashMap::new()).map_err(err)
    }

    fn connect(&mut self, ssid: &str, password: Option<&Secret>, hidden: bool, wait: Duration) -> Result<bool, String> {
        let Some(dev) = self.wifi_device()? else { return Err("no Wi-Fi adapter".into()) };
        // The key management follows what the access point offers (SAE only is `sae`, anything with PSK is `wpa-psk`).
        let key = key_mgmt(self.ap_keys(ssid)?);
        let manager = self.manager()?;
        let root = ObjectPath::try_from("/").map_err(err)?;
        // A saved profile of this network is used again, so the network keeps one profile: with no new password its
        // stored secret is activated; with a new one, the profile takes it.
        if let Some((profile, _)) = self.profiles()?.into_iter().find(|(_, s)| s == ssid) {
            return match password {
                None => {
                    let active = manager
                        .activate_connection(ObjectPath::from(&profile), ObjectPath::from(&dev), root)
                        .map_err(err)?;
                    self.wait_active(&active, wait)
                }
                Some(password) => self.retry_saved(&manager, &profile, &dev, password, key, wait),
            };
        }
        let uuid = new_uuid()?;
        let settings = settings_dict(ssid, password.map(Secret::expose), hidden, &uuid, key);
        let (profile, active) = manager
            .add_and_activate_connection(settings, ObjectPath::from(&dev), root)
            .map_err(err)?;
        let up = self.wait_active(&active, wait)?;
        if !up {
            // The profile made for this attempt is not kept: the next try makes a new one.
            let proxy = SavedConnectionProxyBlocking::builder(&self.conn).path(profile).map_err(err)?.build().map_err(err)?;
            let _ = proxy.delete();
        }
        Ok(up)
    }

    fn apply_ip(&mut self, config: &IpConfig, wait: Duration) -> Result<bool, String> {
        Dbus::apply_ip(self, config, wait)
    }

    fn reload_connections(&mut self) -> Result<(), String> {
        let settings = SettingsProxyBlocking::new(&self.conn).map_err(err)?;
        settings.reload_connections().map(|_| ()).map_err(err)
    }

    fn forget(&mut self, ssid: &str) -> Result<(), String> {
        for (profile, name) in self.profiles()? {
            if name == ssid {
                let proxy = SavedConnectionProxyBlocking::builder(&self.conn).path(profile).map_err(err)?.build().map_err(err)?;
                proxy.delete().map_err(err)?;
            }
        }
        Ok(())
    }
}

/// Signals of NetworkManager wake the owner. A read follows each one; the payload is not trusted.
fn watch(conn: Connection, wake: Sender<Request>) {
    let spawned = thread::Builder::new().name("luna-network-signals".into()).spawn(move || {
        let Ok(rule) = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).sender(NM).map(|b| b.build()) else {
            return;
        };
        let Ok(messages) = zbus::blocking::MessageIterator::for_match_rule(rule, &conn, Some(64)) else { return };
        for message in messages {
            if message.is_ok() && wake.send(Request::RefreshNetwork).is_err() {
                return;
            }
        }
    });
    if let Err(e) = spawned {
        eprintln!("luna: network signals: {e}");
    }
}

pub(super) fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Connectivity from NetworkManager. With the connectivity check off NM reports `unknown`; a connected state then
/// counts as a link (local, site or global).
fn connectivity(value: u32, state: u32) -> Connectivity {
    match value {
        1 => Connectivity::Offline,
        2 => Connectivity::Portal,
        3 => Connectivity::Limited,
        4 => Connectivity::Full,
        _ if state >= 50 => Connectivity::Limited,
        _ => Connectivity::Unknown,
    }
}

/// An access point offered on the Wi-Fi screen: open, or WPA-PSK/SAE. Enterprise (802.1X) and WEP are not.
fn offered(ssid: &[u8], strength: u8, (flags, wpa, rsn): (u32, u32, u32)) -> Option<Network> {
    if ssid.is_empty() {
        return None;
    }
    let keys = wpa | rsn;
    if keys & KEY_8021X != 0 {
        return None;
    }
    let secured = keys & (KEY_PSK | KEY_SAE) != 0;
    let open = flags & AP_FLAG_PRIVACY == 0 && keys == 0;
    if !secured && !open {
        return None;
    }
    Some(Network { ssid: String::from_utf8_lossy(ssid).into_owned(), strength, secured, saved: false })
}

/// One entry per SSID (the strongest), strongest first.
fn sorted(mut found: Vec<Network>) -> Vec<Network> {
    found.sort_by(|a, b| a.ssid.cmp(&b.ssid).then(b.strength.cmp(&a.strength)));
    found.dedup_by(|later, kept| later.ssid == kept.ssid);
    found.sort_by(|a, b| b.strength.cmp(&a.strength).then(a.ssid.cmp(&b.ssid)));
    found
}

/// The SSID of a Wi-Fi profile, from its settings (`GetSettings`, without secrets). None for other types.
fn profile_ssid(dict: &HashMap<String, HashMap<String, OwnedValue>>) -> Option<String> {
    let kind = String::try_from(dict.get("connection")?.get("type")?.try_clone().ok()?).ok()?;
    if kind != WIRELESS_TYPE {
        return None;
    }
    let ssid = Vec::<u8>::try_from(dict.get("802-11-wireless")?.get("ssid")?.try_clone().ok()?).ok()?;
    Some(String::from_utf8_lossy(&ssid).into_owned())
}

/// Key management for a password network from its WPA/RSN flags: `sae` only when SAE is offered and PSK is not;
/// PSK, mixed mode and unknown networks are `wpa-psk`.
fn key_mgmt(keys: u32) -> &'static str {
    if keys & KEY_PSK == 0 && keys & KEY_SAE != 0 {
        "sae"
    } else {
        "wpa-psk"
    }
}

/// The settings for a new Wi-Fi profile, as the `a{sa{sv}}` dictionary `AddAndActivateConnection` takes. The
/// password (`psk`) is the only secret and is only in this dictionary. IPv4 and IPv6 by DHCP (auto).
fn settings_dict<'a>(
    ssid: &'a str,
    password: Option<&'a str>,
    hidden: bool,
    uuid: &'a str,
    key_mgmt: &'static str,
) -> HashMap<&'static str, HashMap<&'static str, Value<'a>>> {
    let mut wireless = HashMap::from([
        ("ssid", Value::from(ssid.as_bytes().to_vec())),
        ("mode", Value::from("infrastructure")),
    ]);
    if hidden {
        wireless.insert("hidden", Value::from(true));
    }
    let mut dict = HashMap::from([
        ("connection", HashMap::from([
            ("id", Value::from(ssid)),
            ("type", Value::from(WIRELESS_TYPE)),
            ("uuid", Value::from(uuid)),
        ])),
        ("ipv4", HashMap::from([("method", Value::from("auto"))])),
        ("ipv6", HashMap::from([("method", Value::from("auto"))])),
    ]);
    if let Some(psk) = password {
        wireless.insert("security", Value::from("802-11-wireless-security"));
        dict.insert("802-11-wireless-security", HashMap::from([
            ("key-mgmt", Value::from(key_mgmt)),
            ("psk", Value::from(psk)),
        ]));
    }
    dict.insert(WIRELESS_TYPE, wireless);
    dict
}

/// A random RFC 4122 version 4 UUID from `/dev/urandom`.
fn new_uuid() -> Result<String, String> {
    let mut b = [0u8; 16];
    File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).map_err(err)?;
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    Ok(format!("{}-{}-{}-{}-{}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_and_psk_are_offered_and_enterprise_or_wep_are_not() {
        assert!(offered(b"Cafe", 60, (0, 0, 0)).is_some_and(|n| !n.secured));
        assert!(offered(b"Casa", 60, (1, 0, KEY_PSK)).is_some_and(|n| n.secured));
        assert!(offered(b"Sae", 60, (1, 0, KEY_SAE)).is_some_and(|n| n.secured));
        assert!(offered(b"Corp", 60, (1, 0, KEY_8021X)).is_none());
        assert!(offered(b"Wep", 60, (1, 0, 0)).is_none());
        assert!(offered(b"", 60, (0, 0, 0)).is_none());
    }

    #[test]
    fn one_entry_per_ssid_strongest_first() {
        let list = vec![
            Network { ssid: "B".into(), strength: 40, secured: false, saved: false },
            Network { ssid: "A".into(), strength: 50, secured: true, saved: false },
            Network { ssid: "A".into(), strength: 80, secured: true, saved: false },
        ];
        let out = sorted(list);
        assert_eq!(out.iter().map(|n| (n.ssid.as_str(), n.strength)).collect::<Vec<_>>(), vec![("A", 80), ("B", 40)]);
    }

    #[test]
    fn connectivity_falls_back_on_state_when_the_check_is_off() {
        assert_eq!(connectivity(4, 70), Connectivity::Full);
        assert_eq!(connectivity(1, 70), Connectivity::Offline);
        assert_eq!(connectivity(0, 70), Connectivity::Limited);
        assert_eq!(connectivity(0, 20), Connectivity::Unknown);
    }

    #[test]
    fn the_password_is_only_in_the_secret_section() {
        let dict = settings_dict("Casa", Some("segredo-123"), false, "u", "wpa-psk");
        assert_eq!(dict["802-11-wireless-security"]["psk"], Value::from("segredo-123"));
        assert!(!dict[WIRELESS_TYPE].contains_key("psk"));
        let open = settings_dict("Cafe", None, true, "u", "wpa-psk");
        assert!(!open.contains_key("802-11-wireless-security"));
        assert_eq!(open[WIRELESS_TYPE]["hidden"], Value::from(true));
    }

    #[test]
    fn sae_only_is_sae_and_mixed_or_psk_is_wpa_psk() {
        assert_eq!(key_mgmt(KEY_SAE), "sae");
        assert_eq!(key_mgmt(KEY_PSK | KEY_SAE), "wpa-psk", "mixed mode stays wpa-psk");
        assert_eq!(key_mgmt(KEY_PSK), "wpa-psk");
        assert_eq!(key_mgmt(0), "wpa-psk", "a hidden network is not seen, so wpa-psk");
        let dict = settings_dict("Wifi6", Some("segredo-123"), false, "u", key_mgmt(KEY_SAE));
        assert_eq!(dict["802-11-wireless-security"]["key-mgmt"], Value::from("sae"));
    }

    #[test]
    fn uuids_have_the_v4_shape() {
        let u = new_uuid().unwrap();
        let parts: Vec<&str> = u.split('-').collect();
        assert_eq!(parts.iter().map(|p| p.len()).collect::<Vec<_>>(), vec![8, 4, 4, 4, 12]);
        assert!(parts[2].starts_with('4'));
    }
}
