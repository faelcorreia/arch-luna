use super::*;

use std::path::PathBuf;
use std::time::{Duration, Instant};

#[test]
fn unreachable_or_bad_addresses_are_offline() {
    assert!(!serverinfo_ok(""));
    assert!(!serverinfo_ok("-x"));
    assert!(!serverinfo_ok("127.0.0.1:1x"), "a broken address does not panic");
}

/// A fake `moonlight` in its own directory: a shell script with `body`, executable.
fn fake_moonlight(name: &str, body: &str) -> (PathBuf, PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("luna-list-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let bin = dir.join("moonlight");
    fs::write(&bin, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
    let log = dir.join("moonlight.log");
    (bin, log)
}

#[test]
fn list_of_a_missing_binary_is_a_failure() {
    let log = std::env::temp_dir().join(format!("luna-list-missing-{}.log", std::process::id()));
    assert_eq!(list_apps("/nonexistent/moonlight", "10.0.0.1", Duration::from_secs(5), &log), Err(AppsError::Failed));
}

/// A list that sleeps forever is killed at the limit: the answer is `TimedOut`, the log says so, and the owner is
/// not held for longer than the limit (`exec` makes the sleep the child itself, so the kill reaches it).
#[test]
fn a_list_past_its_limit_is_killed_and_reported_as_no_answer() {
    let (bin, log) = fake_moonlight("sleeps", "exec sleep 1000");
    let started = Instant::now();
    let result = list_apps(bin.to_str().unwrap(), "10.0.0.1", Duration::from_millis(400), &log);
    assert_eq!(result, Err(AppsError::TimedOut));
    assert!(started.elapsed() < Duration::from_secs(10), "{:?}", started.elapsed());
    let text = fs::read_to_string(&log).unwrap();
    assert!(text.contains("moonlight list 10.0.0.1: no answer in 0 s, killed"), "{text}");
}

/// A list that exits 255 is `Unreachable`; its stderr and exit code go to the log.
#[test]
fn a_list_that_exits_255_is_unreachable_and_its_stderr_is_logged() {
    let (bin, log) = fake_moonlight("refused", "echo 'connection refused' >&2\nexit 255");
    let result = list_apps(bin.to_str().unwrap(), "10.0.0.1", Duration::from_secs(5), &log);
    assert_eq!(result, Err(AppsError::Unreachable));
    let text = fs::read_to_string(&log).unwrap();
    assert!(text.contains("moonlight list 10.0.0.1: exit 255"), "{text}");
    assert!(text.contains("connection refused"), "{text}");
}

/// A list that exits 0 gives its apps from the CSV on stdout.
#[test]
fn a_list_that_succeeds_gives_its_apps() {
    let (bin, log) = fake_moonlight("apps", "printf 'Desktop,1\\nSteam,2\\n'");
    let apps = list_apps(bin.to_str().unwrap(), "10.0.0.1", Duration::from_secs(5), &log).unwrap();
    assert_eq!(apps.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Desktop", "Steam"]);
}

/// A child of the list that inherits stdout and outlives it does not hold the owner: the list is given up after
/// the short grace, not after the whole run of that child (5 s here).
#[test]
fn a_grandchild_that_keeps_the_output_open_does_not_block_the_owner() {
    let (bin, log) = fake_moonlight("grandchild", "(sleep 5) &\nprintf 'Desktop,1\\n'\nexit 0");
    let started = Instant::now();
    let result = list_apps(bin.to_str().unwrap(), "10.0.0.1", Duration::from_secs(30), &log);
    assert_eq!(result, Err(AppsError::Failed));
    assert!(started.elapsed() < Duration::from_secs(4), "{:?}", started.elapsed());
}

#[test]
fn pair_and_stream_arguments_are_fixed_positions() {
    assert_eq!(pair_args("10.0.0.1", "0421"), ["pair", "10.0.0.1", "--pin", "0421"]);
    assert_eq!(stream_args("10.0.0.1", "Steam, Big Picture"), ["stream", "10.0.0.1", "Steam, Big Picture"]);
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
    let mut waiting = VecDeque::new();
    assert!(!stream("/nonexistent/moonlight", "10.0.0.1", "Desktop", &rx, &mut waiting).0);
    assert!(!stream("/bin/true", "10.0.0.1", "-x", &rx, &mut waiting).0, "an app that looks like an option is refused");
    assert!(stream("/bin/true", "10.0.0.1", "Desktop", &rx, &mut waiting).0);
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
