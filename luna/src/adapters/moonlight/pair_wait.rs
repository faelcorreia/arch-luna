//! Waiting for `moonlight pair` while the owner keeps its queue: the child exits, or a `CancelPair` arrives, or the
//! timeout passes. Cancel and timeout kill and reap that child only (never another process). Requests that are not
//! a cancel are kept in order and served by the owner after the pairing. The tests that run real children are in
//! `moonlight.rs` (the owner of the process).

use crate::core::Request;
use std::collections::VecDeque;
use std::process::Child;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

/// While `moonlight pair` runs, the owner looks at its queue and at the child this often.
pub const PAIR_POLL: Duration = Duration::from_millis(100);

/// What ended the wait for `moonlight pair`.
#[derive(Debug, PartialEq, Eq)]
pub enum PairWait {
    Exited,
    Cancelled,
    TimedOut,
}

/// Waits for the pairing child in steps of `PAIR_POLL`. Other requests are pushed to `waiting`.
pub fn wait_pair(child: &mut Child, jobs: &Receiver<Request>, waiting: &mut VecDeque<Request>, timeout: Duration) -> PairWait {
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return PairWait::Exited,
            Ok(None) => {}
            Err(e) => {
                eprintln!("luna: pair wait: {e}");
                return PairWait::Exited;
            }
        }
        if started.elapsed() >= timeout {
            return kill_pair(child, PairWait::TimedOut);
        }
        match jobs.recv_timeout(PAIR_POLL) {
            Ok(Request::CancelPair) => return kill_pair(child, PairWait::Cancelled),
            Ok(req) => waiting.push_back(req),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => thread::sleep(PAIR_POLL),
        }
    }
}

fn kill_pair(child: &mut Child, end: PairWait) -> PairWait {
    let _ = child.kill();
    let _ = child.wait();
    end
}
