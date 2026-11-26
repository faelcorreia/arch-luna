//! The connection in use, as the Network screen shows it (the owner's read over D-Bus): type and name, signal and
//! frequency (Wi-Fi), link speed, MAC, IPv4 address, gateway and DNS in use, and IPv6. Whether the address and the DNS
//! are fixed comes from the profile. Only reads; the change is in `ip.rs`.

use super::nm::{err, Dbus};
use super::proxies::*;
use crate::core::{ActiveLink, LinkKind};
use std::collections::HashMap;
use std::net::Ipv4Addr;

const WIRELESS_TYPE: &str = "802-11-wireless";

impl Dbus {
    /// The connection in use, or None when there is none (`PrimaryConnection` is "/").
    pub(super) fn active_link(&self) -> Result<Option<ActiveLink>, String> {
        let path = self.manager()?.primary_connection().map_err(err)?;
        if path.as_str() == "/" {
            return Ok(None);
        }
        let active = ActiveConnectionProxyBlocking::builder(&self.conn).path(path).map_err(err)?.build().map_err(err)?;
        let profile = active.connection().map_err(err)?;
        let saved = SavedConnectionProxyBlocking::builder(&self.conn).path(profile).map_err(err)?.build().map_err(err)?;
        let settings = saved.get_settings().map_err(err)?;
        let wifi = text(&settings, "connection", "type").as_deref() == Some(WIRELESS_TYPE);
        let kind = if wifi { LinkKind::Wifi } else { LinkKind::Wired };
        let mut link = ActiveLink {
            kind,
            name: if wifi {
                bytes(&settings, WIRELESS_TYPE, "ssid")
            } else {
                text(&settings, "connection", "id")
            }
            .unwrap_or_default(),
            manual: text(&settings, "ipv4", "method").as_deref() == Some("manual"),
            manual_dns: !list(&settings, "ipv4", "dns").is_empty(),
            ..ActiveLink::default()
        };
        if let Some(dev) = active.devices().map_err(err)?.into_iter().next() {
            let device = DeviceProxyBlocking::builder(&self.conn).path(dev.clone()).map_err(err)?.build().map_err(err)?;
            link.mac = device.hw_address().map_err(err)?;
            if wifi {
                let wireless = self.wireless(&dev)?;
                link.speed_mbps = Some(wireless.bitrate().map_err(err)? / 1000);
                let ap = wireless.active_access_point().map_err(err)?;
                if ap.as_str() != "/" {
                    let ap = AccessPointProxyBlocking::builder(&self.conn).path(ap).map_err(err)?.build().map_err(err)?;
                    link.signal = Some(ap.strength().map_err(err)?);
                    link.frequency_mhz = Some(ap.frequency().map_err(err)?);
                }
            } else {
                let wired = WiredProxyBlocking::builder(&self.conn).path(dev).map_err(err)?.build().map_err(err)?;
                link.speed_mbps = Some(wired.speed().map_err(err)?);
            }
        }
        let ip4 = active.ip4_config().map_err(err)?;
        if ip4.as_str() != "/" {
            let cfg = Ip4ConfigProxyBlocking::builder(&self.conn).path(ip4).map_err(err)?.build().map_err(err)?;
            link.address = cfg.address_data().map_err(err)?.first().and_then(address_prefix);
            link.gateway = cfg.gateway().map_err(err)?.parse().ok();
            link.dns = cfg
                .nameserver_data()
                .map_err(err)?
                .iter()
                .filter_map(|d| str_of(d.get("address")))
                .filter_map(|a| a.parse::<Ipv4Addr>().ok())
                .collect();
        }
        let ip6 = active.ip6_config().map_err(err)?;
        if ip6.as_str() != "/" {
            let cfg = Ip6ConfigProxyBlocking::builder(&self.conn).path(ip6).map_err(err)?.build().map_err(err)?;
            link.ipv6 = cfg.address_data().map_err(err)?.first().and_then(|d| {
                let address = str_of(d.get("address"))?;
                let prefix = u32_of(d.get("prefix")).unwrap_or(64);
                Some(format!("{address}/{prefix}"))
            });
        }
        Ok(Some(link))
    }
}

/// The first address of an `AddressData` entry: its address and prefix.
fn address_prefix(d: &HashMap<String, OwnedValue>) -> Option<(Ipv4Addr, u8)> {
    let address = str_of(d.get("address"))?.parse().ok()?;
    let prefix = u8::try_from(u32_of(d.get("prefix"))?).ok()?;
    Some((address, prefix))
}

/// A text value of a settings section (`GetSettings`, no secrets).
fn text(settings: &HashMap<String, HashMap<String, OwnedValue>>, section: &str, key: &str) -> Option<String> {
    str_of(settings.get(section)?.get(key))
}

fn bytes(settings: &HashMap<String, HashMap<String, OwnedValue>>, section: &str, key: &str) -> Option<String> {
    let raw = Vec::<u8>::try_from(settings.get(section)?.get(key)?.try_clone().ok()?).ok()?;
    Some(String::from_utf8_lossy(&raw).into_owned())
}

/// An array of IPv4 addresses in a settings section (`ipv4.dns`, network byte order); empty when absent.
fn list(settings: &HashMap<String, HashMap<String, OwnedValue>>, section: &str, key: &str) -> Vec<Ipv4Addr> {
    let raw = settings
        .get(section)
        .and_then(|s| s.get(key))
        .and_then(|v| Vec::<u32>::try_from(v.try_clone().ok()?).ok())
        .unwrap_or_default();
    raw.into_iter().map(|n| Ipv4Addr::from(n.to_ne_bytes())).collect()
}

fn str_of(value: Option<&OwnedValue>) -> Option<String> {
    String::try_from(value?.try_clone().ok()?).ok()
}

fn u32_of(value: Option<&OwnedValue>) -> Option<u32> {
    u32::try_from(value?.try_clone().ok()?).ok()
}
