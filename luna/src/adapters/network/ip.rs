//! Changing the IPv4 of the connection in use (NetworkManager over D-Bus): the profile is read (`GetSettings`, no
//! secrets), its `ipv4` section is rewritten for the config, the profile is saved (`Update`; NetworkManager keeps the
//! stored secrets that the update does not send), and it is activated again on its device. The answer is whether it
//! came up with the new settings. The password is not touched here.

use super::nm::{err, Dbus};
use super::proxies::*;
use crate::core::{IpConfig, Secret};
use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::time::Duration;

impl Dbus {
    pub(super) fn apply_ip(&self, config: &IpConfig, wait: Duration) -> Result<bool, String> {
        let manager = self.manager()?;
        let path = manager.primary_connection().map_err(err)?;
        if path.as_str() == "/" {
            return Err("no connection in use".into());
        }
        let active = ActiveConnectionProxyBlocking::builder(&self.conn).path(path).map_err(err)?.build().map_err(err)?;
        let profile = active.connection().map_err(err)?;
        let device = active.devices().map_err(err)?.into_iter().next().ok_or("the connection has no device")?;
        let saved = SavedConnectionProxyBlocking::builder(&self.conn).path(profile.clone()).map_err(err)?.build().map_err(err)?;
        let mut dict = saved.get_settings().map_err(err)?;
        // GetSettings sends no secrets, and an Update without the password drops the stored one. A Wi-Fi profile gets
        // its password back from GetSecrets before the update. Without it the change still goes on; the log says only
        // that the secrets were not available (the password is never logged).
        if settings_type(&dict).as_deref() == Some(WIRELESS_TYPE) {
            match saved_psk(&saved) {
                Some(psk) => {
                    let security = dict.entry(WIRELESS_SECURITY.into()).or_default();
                    security.insert("psk".into(), owned(psk.expose())?);
                }
                None => eprintln!("luna: network: secrets not available; the change goes on without them"),
            }
        }
        let mut ipv4 = dict.remove("ipv4").unwrap_or_default();
        ipv4_section(&mut ipv4, config)?;
        dict.insert("ipv4".into(), ipv4);
        saved.update(dict).map_err(err)?;
        let root = ObjectPath::try_from("/").map_err(err)?;
        let next = manager.activate_connection(ObjectPath::from(&profile), ObjectPath::from(&device), root).map_err(err)?;
        self.wait_active(&next, wait)
    }
}

const WIRELESS_TYPE: &str = "802-11-wireless";
const WIRELESS_SECURITY: &str = "802-11-wireless-security";

/// The connection type of a profile (`connection.type`).
fn settings_type(dict: &HashMap<String, HashMap<String, OwnedValue>>) -> Option<String> {
    String::try_from(dict.get("connection")?.get("type")?.try_clone().ok()?).ok()
}

/// The Wi-Fi password of a saved profile, from GetSecrets. None when there is none to read (an open network, or the
/// secrets belong to an agent). Held as a `Secret`: its debug output is masked.
pub(super) fn saved_psk(saved: &SavedConnectionProxyBlocking<'_>) -> Option<Secret> {
    let secrets = saved.get_secrets(WIRELESS_SECURITY).ok()?;
    let psk = String::try_from(secrets.get(WIRELESS_SECURITY)?.get("psk")?.try_clone().ok()?).ok()?;
    Some(Secret::new(psk))
}

/// Rewrites the `ipv4` section for the config. Keys this does not own (route metric, DHCP options) stay as they are.
/// Automatic drops the fixed address, gateway and DNS; a manual DNS list sets `ignore-auto-dns` so DHCP's servers
/// are not used with it.
pub(super) fn ipv4_section(section: &mut HashMap<String, OwnedValue>, config: &IpConfig) -> Result<(), String> {
    for key in ["addresses", "address-data", "gateway", "dns", "ignore-auto-dns"] {
        section.remove(key);
    }
    match config {
        IpConfig::Auto => {
            section.insert("method".into(), owned("auto")?);
        }
        IpConfig::Manual { address, prefix, gateway, dns } => {
            section.insert("method".into(), owned("manual")?);
            let entry = HashMap::from([("address", Value::from(address.to_string())), ("prefix", Value::from(u32::from(*prefix)))]);
            section.insert("address-data".into(), owned(vec![entry])?);
            section.insert("gateway".into(), owned(gateway.to_string())?);
            dns_into(section, dns)?;
        }
        IpConfig::ManualDns { dns } => {
            section.insert("method".into(), owned("auto")?);
            dns_into(section, dns)?;
        }
    }
    Ok(())
}

/// DNS servers as NetworkManager keeps them (`au`, network byte order). Nothing when the list is empty.
fn dns_into(section: &mut HashMap<String, OwnedValue>, dns: &[Ipv4Addr]) -> Result<(), String> {
    if dns.is_empty() {
        return Ok(());
    }
    let raw: Vec<u32> = dns.iter().map(|a| u32::from_ne_bytes(a.octets())).collect();
    section.insert("dns".into(), owned(raw)?);
    section.insert("ignore-auto-dns".into(), owned(true)?);
    Ok(())
}

pub(super) fn owned<'a>(value: impl Into<Value<'a>>) -> Result<OwnedValue, String> {
    OwnedValue::try_from(value.into()).map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(section: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
        String::try_from(section.get(key)?.try_clone().ok()?).ok()
    }

    #[test]
    fn manual_sets_the_address_gateway_and_dns_with_manual_method() {
        let mut s = HashMap::from([("route-metric".to_string(), owned(100i32).unwrap()), ("dns".into(), owned(vec![1u32]).unwrap())]);
        let cfg = IpConfig::Manual {
            address: Ipv4Addr::new(192, 168, 0, 20),
            prefix: 24,
            gateway: Ipv4Addr::new(192, 168, 0, 1),
            dns: vec![Ipv4Addr::new(1, 1, 1, 1)],
        };
        ipv4_section(&mut s, &cfg).unwrap();
        assert_eq!(text(&s, "method").as_deref(), Some("manual"));
        assert_eq!(text(&s, "gateway").as_deref(), Some("192.168.0.1"));
        assert!(s.contains_key("route-metric"), "keys this does not own stay");
        assert!(s.contains_key("address-data"));
        let dns = Vec::<u32>::try_from(s["dns"].try_clone().unwrap()).unwrap();
        assert_eq!(dns, vec![u32::from_ne_bytes([1, 1, 1, 1])]);
        assert!(s.contains_key("ignore-auto-dns"));
    }

    #[test]
    fn automatic_drops_the_fixed_values_and_keeps_dhcp() {
        let mut s = HashMap::from([("method".to_string(), owned("manual").unwrap()), ("gateway".into(), owned("192.168.0.1").unwrap())]);
        ipv4_section(&mut s, &IpConfig::Auto).unwrap();
        assert_eq!(text(&s, "method").as_deref(), Some("auto"));
        assert!(!s.contains_key("gateway"));
        assert!(!s.contains_key("dns"));
        assert!(!s.contains_key("ignore-auto-dns"));
    }

    #[test]
    fn manual_dns_keeps_dhcp_and_ignores_its_dns() {
        let mut s = HashMap::new();
        ipv4_section(&mut s, &IpConfig::ManualDns { dns: vec![Ipv4Addr::new(9, 9, 9, 9)] }).unwrap();
        assert_eq!(text(&s, "method").as_deref(), Some("auto"));
        assert!(s.contains_key("dns"));
        assert!(s.contains_key("ignore-auto-dns"));
        ipv4_section(&mut s, &IpConfig::ManualDns { dns: vec![] }).unwrap();
        assert!(!s.contains_key("dns"), "an empty list goes back to DHCP's DNS");
    }
}
