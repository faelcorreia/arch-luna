//! Power off (item 18): logind's `PowerOff` over D-Bus, on the system bus. The core asks for it after the Power tab or
//! the overlay menu confirmed "Power off?" (and after the save, when there is a password in memory). The owner makes
//! that one call; a failure is logged and answered with `Event::PowerFailed` (a toast), and Luna stays up. Behind the
//! `Logind` trait, so the loop is tested with a fake.

use crate::core::{Event, Request};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

const SERVICE: &str = "org.freedesktop.login1";
const PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";

/// What the owner does with the machine. `System` is logind; the tests use a fake.
pub trait Logind: Send {
    fn power_off(&mut self) -> Result<(), String>;
}

/// The real logind, over the system bus (`Manager.PowerOff(false)`: not interactive, so no polkit prompt).
pub struct System;

impl Logind for System {
    fn power_off(&mut self) -> Result<(), String> {
        let conn = zbus::blocking::Connection::system().map_err(|e| format!("system bus: {e}"))?;
        conn.call_method(Some(SERVICE), PATH, Some(MANAGER), "PowerOff", &(false,))
            .map(|_| ())
            .map_err(|e| format!("PowerOff: {e}"))
    }
}

/// Starts the owner thread. Its requests go to the returned sender; a refused power off comes back on `out`.
pub fn spawn(out: Sender<Event>) -> Sender<Request> {
    let (tx, rx) = mpsc::channel();
    let fallback = out.clone();
    let spawned = thread::Builder::new().name("luna-power".into()).spawn(move || {
        serve(&mut System, &rx, &out);
    });
    if let Err(e) = spawned {
        // No thread: the request can never be done, so the user is told at once.
        eprintln!("luna: power thread: {e}");
        let _ = fallback.send(Event::PowerFailed);
    }
    tx
}

/// Runs each `PowerOff` request in order until the requests are closed. Other requests are ignored. A failure is logged
/// and sent as `Event::PowerFailed`.
pub fn serve(machine: &mut dyn Logind, jobs: &Receiver<Request>, out: &Sender<Event>) {
    while let Ok(req) = jobs.recv() {
        if req == Request::PowerOff {
            if let Err(e) = machine.power_off() {
                eprintln!("luna: power off: {e}");
                if out.send(Event::PowerFailed).is_err() {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Counts the calls; fails when asked to.
    struct Fake {
        calls: usize,
        fail: bool,
    }

    impl Logind for Fake {
        fn power_off(&mut self) -> Result<(), String> {
            self.calls += 1;
            if self.fail {
                Err("refused".into())
            } else {
                Ok(())
            }
        }
    }

    /// Runs the requests and returns how many events came back (each one a refused power off).
    fn run(fake: &mut Fake, requests: Vec<Request>) -> usize {
        let (tx, rx) = mpsc::channel();
        let (ev_tx, ev_rx) = mpsc::channel();
        for r in requests {
            tx.send(r).unwrap();
        }
        drop(tx);
        serve(fake, &rx, &ev_tx);
        drop(ev_tx);
        ev_rx.iter().count()
    }

    #[test]
    fn each_power_off_request_makes_one_call_and_other_requests_none() {
        let mut fake = Fake { calls: 0, fail: false };
        let events = run(&mut fake, vec![Request::RefreshHosts, Request::PowerOff, Request::PowerOff]);
        assert_eq!((fake.calls, events), (2, 0));
    }

    #[test]
    fn a_refused_power_off_does_not_stop_the_loop_and_reaches_the_ui() {
        let mut fake = Fake { calls: 0, fail: true };
        let events = run(&mut fake, vec![Request::PowerOff, Request::PowerOff]);
        assert_eq!((fake.calls, events), (2, 2));
    }
}
