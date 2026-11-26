//! The Manual IP and Manual DNS forms: the values as typed, and the format checks before anything reaches
//! NetworkManager. Pure. An address is dotted-decimal IPv4; the prefix is 8 to 30; the gateway must be another
//! address of the same network; up to two DNS servers, both optional.

use super::super::types::{IpConfig, NetField};
use std::net::Ipv4Addr;

/// Prefix lengths accepted (a /31 or /32 has no room for a gateway on a LAN).
pub const PREFIX_MIN: u8 = 8;
pub const PREFIX_MAX: u8 = 30;
/// Longest IPv4 text ("255.255.255.255").
pub const ADDR_MAX_LEN: usize = 15;
/// Longest prefix text ("30").
pub const PREFIX_MAX_LEN: usize = 2;

/// Why the form is not applied. The text is translated in `ui/screens/netform.slint`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormError {
    Address,
    Prefix,
    Gateway,
    GatewayOutside,
    Dns,
}

/// The values of the forms as typed. Empty text is an empty field.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Values {
    pub address: String,
    pub prefix: String,
    pub gateway: String,
    pub dns1: String,
    pub dns2: String,
}

impl Values {
    pub fn get(&self, field: NetField) -> &str {
        match field {
            NetField::Address => &self.address,
            NetField::Prefix => &self.prefix,
            NetField::Gateway => &self.gateway,
            NetField::Dns1 => &self.dns1,
            NetField::Dns2 => &self.dns2,
        }
    }

    pub fn set(&mut self, field: NetField, text: &str) {
        let text = text.trim().to_string();
        match field {
            NetField::Address => self.address = text,
            NetField::Prefix => self.prefix = text,
            NetField::Gateway => self.gateway = text,
            NetField::Dns1 => self.dns1 = text,
            NetField::Dns2 => self.dns2 = text,
        }
    }
}

/// Longest text a field takes on the keyboard.
pub fn max_len(field: NetField) -> usize {
    match field {
        NetField::Prefix => PREFIX_MAX_LEN,
        _ => ADDR_MAX_LEN,
    }
}

/// The Manual IP form, checked and turned into the config. The first wrong field is the error.
pub fn manual(v: &Values) -> Result<IpConfig, FormError> {
    let address = parse_addr(&v.address).filter(|a| !a.is_unspecified()).ok_or(FormError::Address)?;
    let prefix = parse_prefix(&v.prefix)?;
    let gateway = parse_addr(&v.gateway).ok_or(FormError::Gateway)?;
    if gateway == address || !same_network(address, gateway, prefix) {
        return Err(FormError::GatewayOutside);
    }
    Ok(IpConfig::Manual { address, prefix, gateway, dns: dns(v)? })
}

/// The Manual DNS form: DNS servers only; DHCP keeps the rest.
pub fn manual_dns(v: &Values) -> Result<IpConfig, FormError> {
    Ok(IpConfig::ManualDns { dns: dns(v)? })
}

/// Dotted-decimal IPv4, nothing else (no spaces inside, no IPv6).
pub fn parse_addr(text: &str) -> Option<Ipv4Addr> {
    text.trim().parse().ok()
}

fn parse_prefix(text: &str) -> Result<u8, FormError> {
    match text.trim().parse::<u8>() {
        Ok(p) if (PREFIX_MIN..=PREFIX_MAX).contains(&p) => Ok(p),
        _ => Err(FormError::Prefix),
    }
}

/// The DNS fields that are filled, in order. A filled field that is not IPv4 is the error.
fn dns(v: &Values) -> Result<Vec<Ipv4Addr>, FormError> {
    [&v.dns1, &v.dns2]
        .into_iter()
        .filter(|t| !t.trim().is_empty())
        .map(|t| parse_addr(t).ok_or(FormError::Dns))
        .collect()
}

/// Both addresses are in the same network of the given prefix.
pub fn same_network(a: Ipv4Addr, b: Ipv4Addr, prefix: u8) -> bool {
    let mask = u32::MAX << (32 - u32::from(prefix.min(32)));
    (u32::from(a) & mask) == (u32::from(b) & mask)
}
