//! Owner of the apps request (item 43): Luna makes `GET https://<host>:47984/applist` itself, with the identity of
//! `Moonlight.conf` and the `srvcert` of the paired host (pinned). `moonlight list` is not used for the apps any more
//! (it hung after its answer). `pair` and `stream` stay in `moonlight.rs`. Its parts: `applist/identity.rs` (pure:
//! the identity and the `srvcert` of `Moonlight.conf`), `applist/tls.rs` (the pinned client TLS), `applist/http.rs`
//! (the GET with one deadline), `applist/xml.rs` (pure: the answer). Tests: `applist/tests.rs`, with a local TLS
//! server that the test makes with `openssl`.

mod http;
mod identity;
mod tls;
mod xml;
#[cfg(test)]
mod tests;

use crate::core::{App, AppsError};
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

/// Port of the GameStream HTTPS server (`applist`, `pair`).
pub const HTTPS_PORT: u16 = 47984;
/// The unique ID sent when `Moonlight.conf` has none usable (moonlight-qt sends this one when it does not use its own).
const DEFAULT_UNIQUEID: &str = "0123456789ABCDEF";

/// The apps of the paired host at `address`, asked within `timeout` (`list_timeout_s`). Errors: `Unreachable` when
/// the host is not paired (no identity or no `srvcert` for it), the connection fails, or the server refuses the
/// certificate or answers 401; `TimedOut` when the deadline passes; `Failed` when the answer is not a list of apps.
/// The outcome goes to the Luna log with the time; no key or certificate does.
pub fn fetch(conf: Option<&Path>, address: &str, timeout: Duration) -> Result<Vec<App>, AppsError> {
    fetch_at(conf, address, HTTPS_PORT, timeout)
}

/// `fetch` on another port (the tests' server).
fn fetch_at(conf: Option<&Path>, address: &str, port: u16, timeout: Duration) -> Result<Vec<App>, AppsError> {
    let started = Instant::now();
    let result = request(conf, address, port, timeout);
    let outcome = match &result {
        Ok(apps) => format!("{} apps", apps.len()),
        Err(e) => format!("{e:?}"),
    };
    eprintln!("luna: applist {address}: {outcome} in {} ms", started.elapsed().as_millis());
    result
}

fn request(conf: Option<&Path>, address: &str, port: u16, timeout: Duration) -> Result<Vec<App>, AppsError> {
    if address.is_empty() || address.starts_with('-') {
        return Err(AppsError::Failed);
    }
    let text = conf.and_then(|path| fs::read_to_string(path).ok()).unwrap_or_default();
    let id = identity::parse_identity(&text).ok_or(AppsError::Unreachable)?;
    let pinned = identity::host_srvcert(&text, address).ok_or(AppsError::Unreachable)?;
    let config = tls::client_config(&id.cert_pem, &id.key_pem, &pinned).map_err(|e| {
        eprintln!("luna: applist: {e}");
        AppsError::Unreachable
    })?;
    let target = format!("/applist?uniqueid={}&uuid={}", query_uniqueid(&id.uniqueid), random_uuid());
    let answer = http::get(address, port, &target, config, timeout).map_err(|e| match e {
        http::HttpError::Unreachable => AppsError::Unreachable,
        http::HttpError::Timeout => AppsError::TimedOut,
        http::HttpError::Invalid => AppsError::Failed,
    })?;
    match answer.status {
        200 => {}
        401 => return Err(AppsError::Unreachable),
        _ => return Err(AppsError::Failed),
    }
    let body = String::from_utf8(answer.body).map_err(|_| AppsError::Failed)?;
    xml::parse_apps(&body).map_err(|e| match e {
        xml::ListError::Status(401) => AppsError::Unreachable,
        _ => AppsError::Failed,
    })
}

/// The unique ID as the query takes it: letters and digits only, else the default.
fn query_uniqueid(raw: &str) -> &str {
    if !raw.is_empty() && raw.bytes().all(|b| b.is_ascii_alphanumeric()) {
        raw
    } else {
        DEFAULT_UNIQUEID
    }
}

/// A random 16-byte UUID in hex, as moonlight-qt sends with each request.
fn random_uuid() -> String {
    let mut bytes = [0u8; 16];
    let _ = getrandom::fill(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
