use super::*;

#[test]
fn a_list_that_times_out_or_errors_asks_for_a_log() {
    let ev = Event::Apps { address: "192.168.100.90".into(), result: Err(AppsError::TimedOut) };
    assert_eq!(
        failure_request(&ev),
        Some(Request::SupportLog { reason: "moonlight list 192.168.100.90 failed: timed out".into() })
    );
    let ev = Event::Apps { address: "10.0.0.2".into(), result: Err(AppsError::Unreachable) };
    assert!(matches!(failure_request(&ev), Some(Request::SupportLog { .. })));
}

#[test]
fn a_list_that_works_asks_for_nothing() {
    assert_eq!(failure_request(&Event::Apps { address: "10.0.0.2".into(), result: Ok(Vec::new()) }), None);
}

#[test]
fn a_pairing_that_fails_or_times_out_asks_for_a_log_and_a_paired_one_does_not() {
    let failed = Event::PairResult { address: "10.0.0.2".into(), paired: false };
    assert!(matches!(failure_request(&failed), Some(Request::SupportLog { .. })));
    let timed = Event::PairTimedOut { address: "10.0.0.2".into() };
    assert!(matches!(failure_request(&timed), Some(Request::SupportLog { .. })));
    let ok = Event::PairResult { address: "10.0.0.2".into(), paired: true };
    assert_eq!(failure_request(&ok), None);
}

#[test]
fn a_stream_that_does_not_start_asks_for_a_log_and_a_running_one_does_not() {
    assert!(matches!(failure_request(&Event::StreamEnded { started: false }), Some(Request::SupportLog { .. })));
    assert_eq!(failure_request(&Event::StreamEnded { started: true }), None);
}
