//! The probes with a fake network (no packets) and with 127.0.0.1 listeners (loopback only).

use super::{dns_outcome, gateway_outcome, host_outcome, run, Reach, System};
use crate::core::{Event, Outcome, Reason};
use std::collections::HashMap;
use std::io::{self, ErrorKind};
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::time::Duration;

/// Per-port answer of the fake (`None` accepted, `Some(kind)` the error), and the name answer.
#[derive(Default)]
struct Fake {
    ports: HashMap<u16, Option<ErrorKind>>,
    names: Option<Result<Vec<SocketAddr>, ErrorKind>>,
}

impl Reach for Fake {
    fn connect(&self, addr: SocketAddr, _: Duration) -> io::Result<()> {
        match self.ports.get(&addr.port()) {
            Some(None) => Ok(()),
            Some(Some(kind)) => Err((*kind).into()),
            None => Err(ErrorKind::NetworkUnreachable.into()),
        }
    }

    fn resolve(&self, _: &str, port: u16) -> io::Result<Vec<SocketAddr>> {
        match &self.names {
            Some(Ok(addrs)) => Ok(addrs.iter().map(|a| SocketAddr::new(a.ip(), port)).collect()),
            Some(Err(kind)) => Err((*kind).into()),
            None => Err(ErrorKind::NotFound.into()),
        }
    }
}

fn gw() -> Option<Ipv4Addr> {
    Some(Ipv4Addr::new(192, 168, 0, 1))
}

fn answering(port: u16) -> Fake {
    Fake { ports: HashMap::from([(port, None)]), ..Fake::default() }
}

#[test]
fn gateway_answers_on_port_80() {
    assert_eq!(gateway_outcome(&answering(80), gw()), Outcome::Ok { ms: None });
}

#[test]
fn gateway_refusing_the_port_still_counts_as_reachable() {
    let fake = Fake { ports: HashMap::from([(80, Some(ErrorKind::ConnectionRefused))]), ..Fake::default() };
    assert_eq!(gateway_outcome(&fake, gw()), Outcome::Ok { ms: None });
}

#[test]
fn gateway_timeout_on_80_is_tried_on_53() {
    let fake = Fake {
        ports: HashMap::from([(80, Some(ErrorKind::TimedOut)), (53, None)]),
        ..Fake::default()
    };
    assert_eq!(gateway_outcome(&fake, gw()), Outcome::Ok { ms: None });
}

#[test]
fn gateway_silent_on_both_ports_is_a_timeout() {
    let fake = Fake {
        ports: HashMap::from([(80, Some(ErrorKind::TimedOut)), (53, Some(ErrorKind::TimedOut))]),
        ..Fake::default()
    };
    assert_eq!(gateway_outcome(&fake, gw()), Outcome::Failed(Reason::Timeout));
}

#[test]
fn gateway_without_a_route_is_unreachable_and_no_gateway_is_skipped() {
    let fake = Fake::default();
    assert_eq!(gateway_outcome(&fake, gw()), Outcome::Failed(Reason::Unreachable));
    assert_eq!(gateway_outcome(&fake, None), Outcome::Skipped);
}

#[test]
fn dns_resolves_or_says_why_not() {
    let ok = Fake { names: Some(Ok(vec![SocketAddr::new(Ipv4Addr::new(192, 0, 2, 1).into(), 0)])), ..Fake::default() };
    assert_eq!(dns_outcome(&ok), Outcome::Ok { ms: None });
    let empty = Fake { names: Some(Ok(vec![])), ..Fake::default() };
    assert_eq!(dns_outcome(&empty), Outcome::Failed(Reason::NotResolved));
    let slow = Fake { names: Some(Err(ErrorKind::TimedOut)), ..Fake::default() };
    assert_eq!(dns_outcome(&slow), Outcome::Failed(Reason::Timeout));
    let broken = Fake { names: Some(Err(ErrorKind::Other)), ..Fake::default() };
    assert_eq!(dns_outcome(&broken), Outcome::Failed(Reason::NotResolved));
}

#[test]
fn host_latency_when_accepted_and_refused_or_timeout_otherwise() {
    let addr = SocketAddr::new(Ipv4Addr::new(192, 168, 0, 50).into(), 47989);
    let ok = Fake { ports: HashMap::from([(47989, None)]), names: Some(Ok(vec![addr])) };
    assert!(matches!(host_outcome(&ok, Some("pc"), 47989), Outcome::Ok { ms: Some(_) }));
    let refused = Fake { ports: HashMap::from([(47989, Some(ErrorKind::ConnectionRefused))]), names: Some(Ok(vec![addr])) };
    assert_eq!(host_outcome(&refused, Some("pc"), 47989), Outcome::Failed(Reason::Refused));
    let timeout = Fake { ports: HashMap::from([(47989, Some(ErrorKind::TimedOut))]), names: Some(Ok(vec![addr])) };
    assert_eq!(host_outcome(&timeout, Some("pc"), 47989), Outcome::Failed(Reason::Timeout));
    assert_eq!(host_outcome(&ok, None, 47989), Outcome::Skipped);
}

#[test]
fn run_puts_the_three_lines_together() {
    let event = run(&Fake::default(), None, None);
    assert_eq!(
        event,
        Event::NetProbes {
            gateway: Outcome::Skipped,
            dns: Outcome::Failed(Reason::NotResolved),
            host: Outcome::Skipped,
        }
    );
}

#[test]
fn loopback_listener_is_reached_with_latency_and_a_closed_port_is_refused() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback listener");
    let port = listener.local_addr().expect("address").port();
    assert!(matches!(host_outcome(&System, Some("127.0.0.1"), port), Outcome::Ok { ms: Some(_) }));
    drop(listener);
    assert_eq!(host_outcome(&System, Some("127.0.0.1"), port), Outcome::Failed(Reason::Refused));
}
