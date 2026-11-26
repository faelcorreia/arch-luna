//! Waiting for `moonlight stream` while the owner keeps its queue: the stream runs until its process exits. An
//! `EndStream` or `QuitGame` from the overlay ends it (`terminate` sends SIGTERM; `moonlight.rs`, the owner of the
//! process, gives it). `QuitGame` also asks for `moonlight quit <host>` after it. Other requests are kept in order
//! and served after the stream. Tests that run real children are in `moonlight/tests.rs`.

use crate::core::Request;
use std::collections::VecDeque;
use std::process::Child;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

/// While the stream runs, the owner looks at its queue and at the child this often.
pub const STREAM_POLL: Duration = Duration::from_millis(100);

/// Waits for the stream's child. Returns the host to `moonlight quit` after it, when the user chose Quit game.
pub fn wait_stream(
    child: &mut Child,
    jobs: &Receiver<Request>,
    waiting: &mut VecDeque<Request>,
    terminate: impl Fn(&Child),
) -> Option<String> {
    let mut asked = false;
    let mut quit = None;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return quit,
            Ok(None) => {}
            Err(e) => {
                eprintln!("luna: stream wait: {e}");
                return quit;
            }
        }
        match jobs.recv_timeout(STREAM_POLL) {
            Ok(Request::EndStream) => {
                if !asked {
                    asked = true;
                    terminate(child);
                }
            }
            Ok(Request::QuitGame { address }) => {
                quit = Some(address);
                if !asked {
                    asked = true;
                    terminate(child);
                }
            }
            Ok(req) => waiting.push_back(req),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                if !asked {
                    terminate(child);
                }
                let _ = child.wait();
                return quit;
            }
        }
    }
}
