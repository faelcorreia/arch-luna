//! Support logs (item 41): a Moonlight failure (a host list that errors or times out, a pairing that does not
//! succeed, a stream that does not start) asks the diagnostics owner for a `luna-logs/` file on the boot stick. This
//! domain only says which events are failures and why, in English (the file is read by whoever has the stick); the
//! owner writes the file, rate-limits it and rotates the folder. Tests in `core/support/tests.rs`.

use super::types::{AppsError, Event, Request};

/// The request that logs a Moonlight failure, if `event` is one. Any other event gives `None`.
pub(super) fn failure_request(event: &Event) -> Option<Request> {
    let reason = match event {
        Event::Apps { address, result: Err(e) } => format!("moonlight list {address} failed: {}", apps_reason(*e)),
        Event::PairResult { address, paired: false } => format!("moonlight pair {address}: not paired"),
        Event::PairTimedOut { address } => format!("moonlight pair {address}: timed out"),
        Event::StreamEnded { started: false } => "moonlight stream: the process did not start".to_string(),
        _ => return None,
    };
    Some(Request::SupportLog { reason })
}

fn apps_reason(e: AppsError) -> &'static str {
    match e {
        AppsError::Unreachable => "unreachable (exit 255)",
        AppsError::TimedOut => "timed out",
        AppsError::Failed => "failed to run",
    }
}

#[cfg(test)]
#[path = "support/tests.rs"]
mod tests;
