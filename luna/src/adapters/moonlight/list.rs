//! `moonlight list <host> --csv` with its time limit (`run_list`): the child's exit is polled against the deadline, its
//! output is read by threads so a pipe that a grandchild keeps open cannot hold the owner, and its stderr and exit code
//! go to the Moonlight log. The child is spawned by `moonlight.rs` (the owner of the processes), as `pair_wait` and
//! `stream_wait` take theirs.

use super::parse::parse_apps_csv;
use crate::core::{App, AppsError};
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, ExitStatus};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

/// While `moonlight list` runs, its exit is looked for this often.
const LIST_POLL: Duration = Duration::from_millis(50);
/// After `moonlight list` exits, its output is read for at most this long: a child of it that inherited the pipes
/// and keeps them open must not hold the owner.
const PIPE_GRACE: Duration = Duration::from_secs(2);

/// The child of `list_apps`, already spawned with its pipes: its exit is polled against the deadline, its output read
/// by threads (see `read_in_thread`), and its stderr and exit code appended to `log`.
pub(super) fn run_list(mut child: Child, address: &str, timeout: Duration, log: &Path) -> Result<Vec<App>, AppsError> {
    let stdout = read_in_thread(child.stdout.take());
    let stderr = read_in_thread(child.stderr.take());
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                let stderr = stderr.recv_timeout(PIPE_GRACE).unwrap_or_default();
                append_log(
                    log,
                    &format!(
                        "moonlight list {address}: no answer in {} s, killed\n{}",
                        timeout.as_secs(),
                        String::from_utf8_lossy(&stderr)
                    ),
                );
                return Err(AppsError::TimedOut);
            }
            Ok(None) => thread::sleep(LIST_POLL),
            Err(e) => {
                eprintln!("luna: moonlight list wait: {e}");
                let _ = child.kill();
                let _ = child.wait();
                return Err(AppsError::Failed);
            }
        }
    };
    // One grace window for both pipes: a grandchild holds both, and they must not add up.
    let grace_end = Instant::now() + PIPE_GRACE;
    let stderr = stderr.recv_timeout(grace_end.saturating_duration_since(Instant::now())).unwrap_or_default();
    append_log(
        log,
        &format!(
            "moonlight list {address}: exit {}\n{}",
            describe_exit(&status),
            String::from_utf8_lossy(&stderr)
        ),
    );
    // Output still open after the child exited: a grandchild holds the pipe. The list is not trusted.
    let Ok(stdout) = stdout.recv_timeout(grace_end.saturating_duration_since(Instant::now())) else {
        eprintln!("luna: moonlight list {address}: output kept open after exit");
        return Err(AppsError::Failed);
    };
    match status.code() {
        Some(255) => Err(AppsError::Unreachable),
        _ if !status.success() => Err(AppsError::Failed),
        _ => Ok(parse_apps_csv(&String::from_utf8_lossy(&stdout))),
    }
}

/// Reads a pipe to its end on its own thread. The result comes back on the channel once the pipe is closed (an empty
/// result when there is no pipe). A thread whose pipe a grandchild keeps open stays until that closes.
fn read_in_thread<R: Read + Send + 'static>(pipe: Option<R>) -> Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        let _ = tx.send(bytes);
    });
    rx
}

fn describe_exit(status: &ExitStatus) -> String {
    status.code().map_or_else(|| "killed by a signal".to_string(), |c| c.to_string())
}

/// Appends text to the Moonlight log. If the log cannot be opened, the text is dropped.
fn append_log(log: &Path, text: &str) {
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(log) {
        let _ = file.write_all(text.as_bytes());
    }
}
