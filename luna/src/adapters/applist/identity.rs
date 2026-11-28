//! Pure reading of `Moonlight.conf` for the apps request (QSettings INI, written by moonlight-qt 6.2.0): the identity
//! of `identitymanager.cpp` (`certificate` and `key` as `@ByteArray(...)` PEM, `uniqueid` as text, in the root group)
//! and the `srvcert` of a host (`nvcomputer.cpp`, `hosts\<n>\srvcert`, the PEM of the paired host). The values are
//! unescaped the way Qt writes them (`\n`, `\\`, `\"`, `\xHH`, and the quotes that Qt adds when a value has `=`, `;`
//! or `,`). No I/O here.

use std::collections::BTreeMap;
use zeroize::Zeroizing;

/// The client identity of moonlight-qt: the PEM certificate chain and key, and the unique ID sent in the query.
pub struct Identity {
    pub uniqueid: String,
    pub cert_pem: Vec<u8>,
    pub key_pem: Zeroizing<Vec<u8>>,
}

/// One `key=value` line of the file, with its section (empty for the root) and the unescaped value.
struct Entry {
    section: String,
    key: String,
    value: String,
}

/// Reads the identity from the text of `Moonlight.conf`. `None` when the certificate or the key is missing.
pub fn parse_identity(text: &str) -> Option<Identity> {
    let entries = entries(text);
    let cert_pem = byte_array(root_value(&entries, "certificate")?)?;
    let key_pem = Zeroizing::new(byte_array(root_value(&entries, "key")?)?);
    let uniqueid = root_value(&entries, "uniqueid").unwrap_or_default().to_string();
    Some(Identity { uniqueid, cert_pem, key_pem })
}

/// The `srvcert` (PEM) of the paired host whose address is `address`. The address is the one `parse_conf` shows on
/// the card: the first non-empty of `localaddress`, `manualaddress`, `remoteaddress`. `None` when the host is not
/// in the file or has no `srvcert` (not paired).
pub fn host_srvcert(text: &str, address: &str) -> Option<Vec<u8>> {
    #[derive(Default)]
    struct Host {
        addresses: [String; 3],
        srvcert: Option<String>,
    }
    let mut hosts: BTreeMap<u32, Host> = BTreeMap::new();
    for e in entries(text) {
        let full = if e.section.is_empty() || e.section == "General" {
            e.key.clone()
        } else {
            format!("{}\\{}", e.section, e.key)
        };
        let Some((index, field)) = full.strip_prefix("hosts\\").and_then(|r| r.split_once('\\')) else { continue };
        let Ok(index) = index.parse::<u32>() else { continue };
        let host = hosts.entry(index).or_default();
        match field {
            "localaddress" => host.addresses[0] = e.value,
            "manualaddress" => host.addresses[1] = e.value,
            "remoteaddress" => host.addresses[2] = e.value,
            "srvcert" => host.srvcert = Some(e.value),
            _ => {}
        }
    }
    hosts
        .into_values()
        .find(|h| h.addresses.iter().find(|a| !a.is_empty()).map(String::as_str) == Some(address))
        .and_then(|h| h.srvcert)
        .filter(|cert| !cert.is_empty())
        .and_then(|cert| byte_array(&cert))
}

/// Every `key=value` line, with the section it is under. Comments and section headers are not entries.
fn entries(text: &str) -> Vec<Entry> {
    let mut section = String::new();
    let mut out = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.to_string();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        out.push(Entry { section: section.clone(), key: key.trim().to_string(), value: unescape(value.trim()) });
    }
    out
}

/// The last value of `key` in the root group (`[General]` or no section): later lines win, as in QSettings.
fn root_value<'a>(entries: &'a [Entry], key: &str) -> Option<&'a str> {
    entries
        .iter()
        .rev()
        .find(|e| (e.section.is_empty() || e.section == "General") && e.key == key)
        .map(|e| e.value.as_str())
}

/// The bytes of a QSettings `@ByteArray(...)` value (already unescaped). `None` for any other value.
fn byte_array(value: &str) -> Option<Vec<u8>> {
    let inner = value.strip_prefix("@ByteArray(")?.strip_suffix(')')?;
    (!inner.is_empty()).then(|| inner.as_bytes().to_vec())
}

/// Unescapes a QSettings value: surrounding quotes go, and `\a \b \f \n \r \t \v \0`, `\xHH` (hex digits as far as
/// they go), and `\c` for any other `c` are read as Qt writes them.
fn unescape(raw: &str) -> String {
    let quoted = raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"');
    let body = if quoted { &raw[1..raw.len() - 1] } else { raw };
    let mut out = String::with_capacity(body.len());
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('a') => out.push('\u{7}'),
            Some('b') => out.push('\u{8}'),
            Some('f') => out.push('\u{c}'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('v') => out.push('\u{b}'),
            Some('0') => out.push('\0'),
            Some('x') => {
                let mut hex = String::new();
                while let Some(h) = chars.peek().filter(|h| h.is_ascii_hexdigit()).copied() {
                    hex.push(h);
                    chars.next();
                }
                if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    out.push(ch);
                }
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The value as QSettings writes it: `@ByteArray(...)` with the newlines escaped, and quotes when it has `=`.
    fn qt_bytes(pem: &str) -> String {
        let escaped = pem.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
        let value = format!("@ByteArray({escaped})");
        if value.contains(['=', ';', ',']) { format!("\"{value}\"") } else { value }
    }

    const CERT: &str = "-----BEGIN CERTIFICATE-----\nMIIBszCCAVygAwIBAgIBAD==\n-----END CERTIFICATE-----\n";
    const KEY: &str = "-----BEGIN PRIVATE KEY-----\nMIIEvQIBADAN+/Bgk=\n-----END PRIVATE KEY-----\n";

    #[test]
    fn the_identity_is_read_from_the_general_group_with_its_pem_bytes() {
        let text = format!(
            "[General]\nwidth=3840\nuniqueid=e71259f38987a2ea\ncertificate={}\nkey={}\n",
            qt_bytes(CERT),
            qt_bytes(KEY)
        );
        let id = parse_identity(&text).unwrap();
        assert_eq!(id.uniqueid, "e71259f38987a2ea");
        assert_eq!(id.cert_pem, CERT.as_bytes());
        assert_eq!(id.key_pem.as_slice(), KEY.as_bytes());
    }

    #[test]
    fn a_missing_certificate_or_key_is_no_identity() {
        let only_cert = format!("[General]\ncertificate={}\n", qt_bytes(CERT));
        let only_key = format!("[General]\nkey={}\n", qt_bytes(KEY));
        assert!(parse_identity(&only_cert).is_none());
        assert!(parse_identity(&only_key).is_none());
        assert!(parse_identity("").is_none());
    }

    #[test]
    fn the_srvcert_of_the_host_at_that_address_is_pinned_bytes() {
        let text = format!(
            "hosts\\size=2\nhosts\\1\\hostname=ghost-pc\nhosts\\1\\localaddress=192.168.100.90\nhosts\\1\\srvcert={}\n\
             hosts\\2\\hostname=Other\nhosts\\2\\remoteaddress=10.0.0.9\nhosts\\2\\srvcert=\n",
            qt_bytes(CERT)
        );
        assert_eq!(host_srvcert(&text, "192.168.100.90").unwrap(), CERT.as_bytes());
        assert!(host_srvcert(&text, "10.0.0.9").is_none(), "an empty srvcert is not paired");
        assert!(host_srvcert(&text, "10.0.0.1").is_none(), "an unknown address is not paired");
    }

    #[test]
    fn hosts_under_their_section_are_read_too() {
        let text = format!("[hosts]\n1\\localaddress=10.0.0.4\n1\\srvcert={}\n", qt_bytes(CERT));
        assert_eq!(host_srvcert(&text, "10.0.0.4").unwrap(), CERT.as_bytes());
    }

    #[test]
    fn qt_escapes_are_read_back() {
        assert_eq!(unescape("\"a\\\\b\\\"c\""), "a\\b\"c");
        assert_eq!(unescape("\\x41\\x42"), "AB");
        assert_eq!(unescape("x\\nz\\tq"), "x\nz\tq");
        assert_eq!(unescape("\"quoted\""), "quoted");
    }
}
