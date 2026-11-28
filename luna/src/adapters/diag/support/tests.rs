use super::*;
use std::fs;

fn names(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn the_first_log_is_due_and_the_next_one_waits_for_the_gap() {
    let now = Instant::now();
    assert!(due(None, now));
    assert!(!due(Some(now), now + Duration::from_secs(29)));
    assert!(due(Some(now), now + Duration::from_secs(30)));
}

#[test]
fn rotation_keeps_twenty_with_the_new_one_and_drops_the_oldest() {
    let mut all: Vec<String> = (0..25).map(|i| format!("20261128-{i:06}.txt")).collect();
    all.push("notes.md".into());
    let gone = to_delete(all);
    assert_eq!(gone.len(), 25 - 19);
    assert_eq!(gone.first().map(String::as_str), Some("20261128-000000.txt"));
    assert_eq!(gone.last().map(String::as_str), Some("20261128-000005.txt"));
}

#[test]
fn an_empty_or_small_folder_deletes_nothing() {
    assert!(to_delete(Vec::new()).is_empty());
    assert!(to_delete(names(&["20261128-101010.txt", "20261128-101011.txt"])).is_empty());
}

#[test]
fn a_short_text_is_written_whole_and_a_long_one_keeps_its_end() {
    assert_eq!(cap("abc"), b"abc".to_vec());
    let long = format!("{}END", "x".repeat(MAX_BYTES + 100));
    let out = cap(&long);
    assert!(out.len() <= MAX_BYTES);
    assert!(out.ends_with(b"END"));
    assert!(out.starts_with(b"[... cut"));
}

#[test]
fn a_cut_never_splits_a_character() {
    let long = "é".repeat(MAX_BYTES);
    let out = cap(&long);
    assert!(out.len() <= MAX_BYTES);
    assert!(std::str::from_utf8(&out).is_ok());
}

#[test]
fn the_file_name_is_the_stamp_and_txt() {
    assert_eq!(file_name("20261128-101010"), "20261128-101010.txt");
}

#[test]
fn a_stick_keeps_twenty_logs_and_the_newest_one_is_whole() {
    let dir = std::env::temp_dir().join(format!("luna-support-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for i in 0..25 {
        store(&dir, &format!("20261128-1010{i:02}"), &format!("Arch Luna log {i}\n")).unwrap();
    }
    let mut left: Vec<String> = fs::read_dir(dir.join(DIR))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left.len(), MAX_FILES);
    assert_eq!(left.first().map(String::as_str), Some("20261128-101005.txt"));
    assert_eq!(left.last().map(String::as_str), Some("20261128-101024.txt"));
    let newest = fs::read_to_string(dir.join(DIR).join("20261128-101024.txt")).unwrap();
    assert_eq!(newest, "Arch Luna log 24\n");
    fs::remove_dir_all(&dir).unwrap();
}
