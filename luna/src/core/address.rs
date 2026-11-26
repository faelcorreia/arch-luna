//! Host address check for "Add host by IP": an IPv4, an IPv6 (with an IPv4 tail allowed) or a host name. Pure:
//! no DNS and no sockets; a name is only checked for its shape.

/// Longest host address accepted (the limit of a DNS name).
pub const MAX_LEN: usize = 253;

/// Whether `text` is an IPv4, an IPv6 or a host name.
pub fn is_valid(text: &str) -> bool {
    is_ipv4(text) || is_ipv6(text) || is_name(text)
}

fn is_ipv4(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() == 4
        && parts.iter().all(|p| {
            (1..=3).contains(&p.len())
                && p.bytes().all(|b| b.is_ascii_digit())
                && p.parse::<u16>().is_ok_and(|n| n <= 255)
        })
}

fn is_ipv6(s: &str) -> bool {
    if !s.contains(':') || s.contains(":::") || s.matches("::").count() > 1 {
        return false;
    }
    match s.find("::") {
        // Compressed: at least one group is left out, so at most seven groups are written.
        Some(i) => {
            let (head, tail) = (&s[..i], &s[i + 2..]);
            match (groups(head, false), groups(tail, true)) {
                (Some(a), Some(b)) => a + b <= 7,
                _ => false,
            }
        }
        None => groups(s, true) == Some(8),
    }
}

/// Counts the 16-bit groups of a part of an IPv6 address. An IPv4 tail counts as two groups, only at the end.
fn groups(part: &str, v4_tail: bool) -> Option<usize> {
    if part.is_empty() {
        return Some(0);
    }
    let items: Vec<&str> = part.split(':').collect();
    let mut n = 0;
    for (i, g) in items.iter().enumerate() {
        if v4_tail && i + 1 == items.len() && g.contains('.') {
            if !is_ipv4(g) {
                return None;
            }
            n += 2;
        } else if (1..=4).contains(&g.len()) && g.bytes().all(|b| b.is_ascii_hexdigit()) {
            n += 1;
        } else {
            return None;
        }
    }
    Some(n)
}

/// A host name: dot-separated labels of letters, digits and hyphens, no label starting or ending with a hyphen.
/// A text of digits and dots only is an IPv4 that failed the check above, so it is not a name.
fn is_name(s: &str) -> bool {
    if s.is_empty() || s.len() > MAX_LEN || s.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return false;
    }
    s.split('.').all(|label| {
        let b = label.as_bytes();
        !b.is_empty()
            && b.len() <= 63
            && b[0] != b'-'
            && b[b.len() - 1] != b'-'
            && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'-')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipv4_addresses() {
        for ok in ["192.168.0.10", "0.0.0.0", "255.255.255.255", "10.1.2.3"] {
            assert!(is_valid(ok), "{ok}");
        }
        for bad in ["256.1.1.1", "1.2.3", "1.2.3.4.5", "1.2.3.", "1..2.3", "-1.2.3.4", "192.168.0.300"] {
            assert!(!is_valid(bad), "{bad}");
        }
    }

    #[test]
    fn ipv6_addresses() {
        for ok in ["::1", "::", "fe80::1", "2001:db8::1", "2001:0db8:0000:0000:0000:ff00:0042:8329", "::ffff:192.0.2.1"] {
            assert!(is_valid(ok), "{ok}");
        }
        for bad in ["1::2::3", ":::1", "12345::1", "1:2:3:4:5:6:7:8:9", "1:2:3:4:5:6:7::8:9", "g::1", "fe80::1%eth0"] {
            assert!(!is_valid(bad), "{bad}");
        }
    }

    #[test]
    fn host_names() {
        for ok in ["pc-sala", "gaming.local", "a", "PC1.lan.home"] {
            assert!(is_valid(ok), "{ok}");
        }
        for bad in ["", "-pc", "pc-", "a..b", "pc.", "pc sala", "a_b", "x".repeat(64).as_str()] {
            assert!(!is_valid(bad), "{bad}");
        }
        assert!(!is_valid(&format!("{}.lan", "a".repeat(250))), "longer than the limit");
    }
}
