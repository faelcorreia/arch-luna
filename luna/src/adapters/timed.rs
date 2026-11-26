//! The process runner of the audio and display owners: a program with a time limit, and a long-running child whose
//! output is read on its own thread. It is the only `Command::new` of those owners (the allowlist in ARCH.md). A
//! child past its limit is killed, so a stuck tool never holds the owner (and through it, the UI) for long.

use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Why a program did not run to a clean end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    /// The program is not installed (or not executable): the caller may try another one.
    NotFound,
    /// It ran and failed, or it was killed after its limit.
    Failed(String),
}

/// Runs `program args` and returns its stdout, or an error: not found, a non-zero exit, or killed after `limit`.
pub fn output(program: &str, args: &[&str], limit: Duration) -> Result<String, RunError> {
    run(program, args, limit, true)
}

/// Runs `program args` for its effect only; stdout is discarded.
pub fn status(program: &str, args: &[&str], limit: Duration) -> Result<(), RunError> {
    run(program, args, limit, false).map(|_| ())
}

fn run(program: &str, args: &[&str], limit: Duration, capture: bool) -> Result<String, RunError> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(if capture { Stdio::piped() } else { Stdio::null() })
        .spawn()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => RunError::NotFound,
            _ => RunError::Failed(format!("{program}: {e}")),
        })?;
    // Read on a thread, so a full pipe never holds the wait below.
    let reader = child.stdout.take().map(|mut out| {
        thread::spawn(move || {
            let mut text = String::new();
            let _ = out.read_to_string(&mut text);
            text
        })
    });
    let deadline = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let text = reader.and_then(|r| r.join().ok()).unwrap_or_default();
                return if status.success() { Ok(text) } else { Err(RunError::Failed(format!("{program}: {status}"))) };
            }
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(RunError::Failed(format!("{program}: no answer in {}s", limit.as_secs())));
            }
            Ok(None) => thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(RunError::Failed(format!("{program}: {e}"))),
        }
    }
}

/// Starts a child whose stdout is read line by line (`pactl subscribe`). The caller owns it: dropping it kills it.
pub fn spawn_lines(program: &str, args: &[&str]) -> Result<Child, RunError> {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => RunError::NotFound,
            _ => RunError::Failed(format!("{program}: {e}")),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_stdout_of_a_program() {
        assert_eq!(output("printf", &["hi"], Duration::from_secs(5)).unwrap(), "hi");
    }

    #[test]
    fn a_missing_program_is_not_found() {
        assert_eq!(status("no-such-program-luna", &[], Duration::from_secs(1)), Err(RunError::NotFound));
    }

    #[test]
    fn a_failing_program_is_an_error() {
        assert!(matches!(status("false", &[], Duration::from_secs(5)), Err(RunError::Failed(_))));
    }

    #[test]
    fn a_program_past_its_limit_is_killed() {
        let start = Instant::now();
        let r = status("sleep", &["30"], Duration::from_millis(200));
        assert!(matches!(r, Err(RunError::Failed(ref m)) if m.contains("no answer")), "{r:?}");
        assert!(start.elapsed() < Duration::from_secs(10));
    }
}
