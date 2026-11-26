//! Pure parsing of what the Moonlight owner reads: `Moonlight.conf` (the QSettings hosts), the CSV of
//! `moonlight list --csv`, and the `serverinfo` status line. No I/O here: the owner in `adapters/moonlight.rs`
//! reads the bytes and passes them in.

use crate::core::App;
use std::collections::BTreeMap;

/// A host as written in `Moonlight.conf`. `paired` is `srvcert` present (QSettings array `hosts`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfHost {
    pub name: String,
    pub address: String,
    pub paired: bool,
}

/// Parses the QSettings (INI) hosts of `Moonlight.conf`. Keys are `hosts\<n>\<field>`, written either
/// under a `[hosts]` section or as a full key in the root group. Fields used: `hostname`,
/// `localaddress`, `manualaddress`, `remoteaddress` (first non-empty wins) and `srvcert`.
pub fn parse_conf(text: &str) -> Vec<ConfHost> {
    #[derive(Default)]
    struct Partial {
        name: String,
        local: String,
        manual: String,
        remote: String,
        paired: bool,
    }
    let mut section = String::new();
    let mut hosts: BTreeMap<u32, Partial> = BTreeMap::new();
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
        let full = if section.is_empty() { key.trim().to_string() } else { format!("{section}\\{}", key.trim()) };
        let Some(rest) = full.strip_prefix("hosts\\") else { continue };
        let Some((index, field)) = rest.split_once('\\') else { continue };
        let Ok(index) = index.parse::<u32>() else { continue };
        let entry = hosts.entry(index).or_default();
        let value = value.trim();
        match field {
            "hostname" => entry.name = value.to_string(),
            "localaddress" => entry.local = value.to_string(),
            "manualaddress" => entry.manual = value.to_string(),
            "remoteaddress" => entry.remote = value.to_string(),
            "srvcert" => entry.paired = !value.is_empty(),
            _ => {}
        }
    }
    hosts
        .into_values()
        .filter_map(|h| {
            let address = [h.local, h.manual, h.remote].into_iter().find(|a| !a.is_empty()).unwrap_or_default();
            let name = if h.name.is_empty() { address.clone() } else { h.name };
            if name.is_empty() {
                return None;
            }
            Some(ConfHost { name, address, paired: h.paired })
        })
        .collect()
}

/// True for an HTTP/1.x status line with code 200.
pub fn status_is_ok(head: &[u8]) -> bool {
    head.starts_with(b"HTTP/1.") && head.split(|b| *b == b' ').nth(1) == Some(b"200".as_slice())
}

/// Rows `name,id,...`; rows whose second field is not a number (a header) are skipped.
pub fn parse_apps_csv(text: &str) -> Vec<App> {
    text.lines()
        .filter_map(|line| {
            let fields = split_csv_line(line.trim_end_matches('\r'));
            if fields.len() < 2 {
                return None;
            }
            let id = fields[1].trim().parse::<u32>().ok()?;
            let name = fields[0].trim().to_string();
            if name.is_empty() {
                return None;
            }
            Some(App { id, name })
        })
        .collect()
}

/// One CSV line: commas split fields, `"..."` quotes a field, and `""` inside quotes is one quote.
pub fn split_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (quoted, c) {
            (true, '"') => {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cur.push('"');
                } else {
                    quoted = false;
                }
            }
            (true, c) => cur.push(c),
            (false, '"') => quoted = true,
            (false, ',') => fields.push(std::mem::take(&mut cur)),
            (false, c) => cur.push(c),
        }
    }
    fields.push(cur);
    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONF: &str = "\
[General]
version=1

[hosts]
size=3
1\\hostname=Gaming PC
1\\localaddress=192.168.1.20
1\\uuid=abc
1\\srvcert=@ByteArray(\\x30\\x82)
2\\hostname=Office
2\\remoteaddress=example.invalid
3\\hostname=Old box
3\\localaddress=192.168.1.30
3\\srvcert=
";

    #[test]
    fn conf_hosts_keep_order_address_and_paired_flag() {
        let hosts = parse_conf(CONF);
        assert_eq!(hosts.len(), 3);
        assert_eq!(hosts[0], ConfHost { name: "Gaming PC".into(), address: "192.168.1.20".into(), paired: true });
        assert_eq!(hosts[1].address, "example.invalid", "remote address is the fallback");
        assert!(!hosts[1].paired, "no srvcert means not paired");
        assert!(!hosts[2].paired, "an empty srvcert means not paired");
    }

    #[test]
    fn conf_accepts_keys_in_the_root_group() {
        let text = "hosts\\size=1\nhosts\\1\\hostname=Root\nhosts\\1\\localaddress=10.0.0.5\nhosts\\1\\srvcert=x\n";
        assert_eq!(parse_conf(text), vec![ConfHost { name: "Root".into(), address: "10.0.0.5".into(), paired: true }]);
    }

    #[test]
    fn conf_without_hosts_is_empty() {
        assert!(parse_conf("[General]\nversion=1\n").is_empty());
        assert!(parse_conf("").is_empty());
    }

    #[test]
    fn csv_handles_quotes_and_escaped_quotes() {
        assert_eq!(split_csv_line("Desktop,1"), vec!["Desktop", "1"]);
        assert_eq!(split_csv_line("\"Steam, Big Picture\",2"), vec!["Steam, Big Picture", "2"]);
        assert_eq!(split_csv_line("\"Doom \"\"Eternal\"\"\",3"), vec!["Doom \"Eternal\"", "3"]);
        assert_eq!(split_csv_line("a,,b"), vec!["a", "", "b"]);
    }

    #[test]
    fn apps_csv_skips_headers_and_blank_lines() {
        let text = "Name,ID\r\nDesktop,1\r\n\r\n\"Steam, Big Picture\",2\n";
        let apps = parse_apps_csv(text);
        assert_eq!(apps.len(), 2);
        assert_eq!((apps[0].name.as_str(), apps[0].id), ("Desktop", 1));
        assert_eq!((apps[1].name.as_str(), apps[1].id), ("Steam, Big Picture", 2));
    }

    #[test]
    fn serverinfo_status_line() {
        assert!(status_is_ok(b"HTTP/1.1 200 OK\r\n"));
        assert!(!status_is_ok(b"HTTP/1.1 404 Not Found\r\n"));
        assert!(!status_is_ok(b""));
        assert!(!status_is_ok(b"SSH-2.0-OpenSSH"));
    }
}
