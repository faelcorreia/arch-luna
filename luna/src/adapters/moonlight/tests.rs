use super::*;


#[test]
fn unreachable_or_bad_addresses_are_offline() {
    assert!(!serverinfo_ok(""));
    assert!(!serverinfo_ok("-x"));
    assert!(!serverinfo_ok("127.0.0.1:1x"), "a broken address does not panic");
}

#[test]
fn pair_and_stream_arguments_are_fixed_positions() {
    assert_eq!(pair_args("10.0.0.1", "0421"), ["pair", "10.0.0.1", "--pin", "0421"]);
    assert_eq!(stream_args("10.0.0.1", "Steam, Big Picture"), ["stream", "10.0.0.1", "Steam, Big Picture"]);
}

#[test]
fn pair_runs_offscreen_and_stream_keeps_its_window() {
    assert_eq!(PAIR_ENV, [("QT_QPA_PLATFORM", "offscreen")]);
}

#[test]
fn pin_has_four_digits() {
    for _ in 0..50 {
        let pin = make_pin();
        assert_eq!(pin.len(), 4, "{pin}");
        assert!(pin.bytes().all(|b| b.is_ascii_digit()), "{pin}");
    }
}

#[test]
fn a_stream_that_cannot_start_reports_it() {
    let (_tx, rx) = std::sync::mpsc::channel();
    let (out, events) = std::sync::mpsc::channel();
    let mut waiting = VecDeque::new();
    assert!(!stream("/nonexistent/moonlight", "10.0.0.1", "Desktop", &rx, &mut waiting, &out).0);
    assert!(events.try_recv().is_err(), "no StreamStarted when the process did not start");
    assert!(!stream("/bin/true", "10.0.0.1", "-x", &rx, &mut waiting, &out).0, "an app that looks like an option is refused");
    assert!(stream("/bin/true", "10.0.0.1", "Desktop", &rx, &mut waiting, &out).0);
    assert_eq!(events.try_recv(), Ok(Event::StreamStarted), "the started stream is announced");
}

/// `wait_stream` on a real child (a sleep): End stream ends it with SIGTERM and asks no quit; Quit game also returns
/// the host to quit; other requests wait in order; a stream that ends on its own returns no quit.
#[test]
fn end_stream_and_quit_game_end_the_child_and_other_requests_wait() {
    let sleep = || spawn_child("/bin/sleep", &["30"]);
    let (tx, rx) = std::sync::mpsc::channel();
    let mut waiting = VecDeque::new();
    tx.send(Request::RefreshHosts).unwrap();
    tx.send(Request::EndStream).unwrap();
    let mut child = sleep();
    assert_eq!(wait_stream(&mut child, &rx, &mut waiting, terminate), None);
    assert!(child.try_wait().unwrap().is_some());
    assert_eq!(waiting.pop_front(), Some(Request::RefreshHosts));

    tx.send(Request::QuitGame { address: "10.0.0.1".into() }).unwrap();
    let mut child = sleep();
    assert_eq!(wait_stream(&mut child, &rx, &mut waiting, terminate), Some("10.0.0.1".to_string()));
    assert!(child.try_wait().unwrap().is_some());

    let quiet = std::sync::mpsc::channel().1;
    let mut child = spawn_child("/bin/true", &[]);
    assert_eq!(wait_stream(&mut child, &quiet, &mut VecDeque::new(), terminate), None);
}

#[test]
fn quit_is_the_moonlight_quit_command_for_the_host() {
    assert_eq!(quit_args("10.0.0.1"), ["quit", "10.0.0.1"]);
}

#[test]
fn paired_only_with_a_srvcert_in_the_conf() {
    let dir = std::env::temp_dir().join(format!("luna-pair-test-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let conf = dir.join("Moonlight.conf");
    fs::write(&conf, "[hosts]\n1\\hostname=A\n1\\localaddress=10.0.0.4\n1\\srvcert=x\n2\\hostname=B\n2\\localaddress=10.0.0.5\n")
        .unwrap();
    assert!(is_paired(Some(&conf), "10.0.0.4"));
    assert!(!is_paired(Some(&conf), "10.0.0.5"));
    assert!(!is_paired(Some(&conf), "10.0.0.6"));
    assert!(!is_paired(None, "10.0.0.4"));
    let _ = fs::remove_dir_all(&dir);
}

/// `wait_pair` on real children: cancel and timeout kill the child (and keep the other requests in order), and a
/// child that exits in time is left alone.
#[test]
fn pair_child_is_killed_on_cancel_or_timeout_only() {
    let sleep = || spawn_child("/bin/sleep", &["30"]);
    let (tx, rx) = mpsc::channel();
    tx.send(Request::RefreshHosts).unwrap();
    tx.send(Request::CancelPair).unwrap();
    let (mut child, mut waiting) = (sleep(), VecDeque::new());
    assert_eq!(wait_pair(&mut child, &rx, &mut waiting, Duration::from_secs(30)), PairWait::Cancelled);
    assert!(child.try_wait().unwrap().is_some());
    assert_eq!(waiting, VecDeque::from([Request::RefreshHosts]));
    let (_keep, quiet) = mpsc::channel::<Request>();
    let mut child = sleep();
    assert_eq!(wait_pair(&mut child, &quiet, &mut VecDeque::new(), Duration::from_millis(300)), PairWait::TimedOut);
    assert!(child.try_wait().unwrap().is_some());
    let mut child = spawn_child("/bin/true", &[]);
    assert_eq!(wait_pair(&mut child, &quiet, &mut VecDeque::new(), Duration::from_secs(30)), PairWait::Exited);
}
