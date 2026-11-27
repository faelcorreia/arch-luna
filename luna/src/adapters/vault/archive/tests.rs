//! The archive: what is saved, what is refused on restore, and that a refused archive writes nothing. The malicious
//! entries are written byte by byte (a header with the name, the type and the link set by hand), because the `tar`
//! builder itself will not write them.

use super::{build, restore};
use crate::core::VaultError;
use std::fs;
use std::path::{Path, PathBuf};
use tar::{EntryType, Header};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("luna-archive-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// One tar entry with the given name, type, link target and body, written as raw header bytes.
fn raw_entry(name: &str, kind: EntryType, link: Option<&str>, body: &[u8]) -> Vec<u8> {
    let mut h = Header::new_old();
    {
        let old = h.as_old_mut();
        old.name[..name.len()].copy_from_slice(name.as_bytes());
        if let Some(link) = link {
            old.linkname[..link.len()].copy_from_slice(link.as_bytes());
        }
    }
    h.set_entry_type(kind);
    h.set_mode(0o600);
    h.set_size(body.len() as u64);
    h.set_cksum();
    let mut out = h.as_bytes().to_vec();
    out.extend_from_slice(body);
    out.resize(out.len().div_ceil(512) * 512, 0);
    out
}

fn archive(entries: &[Vec<u8>]) -> Vec<u8> {
    let mut out: Vec<u8> = entries.concat();
    out.extend_from_slice(&[0u8; 1024]);
    out
}

fn fill(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

#[test]
fn save_then_restore_puts_the_allowed_paths_back() {
    let src = scratch("src");
    fill(&src, "etc/NetworkManager/system-connections/Casa.nmconnection", "[wifi]\nssid=Casa\n");
    fill(&src, "root/.config/luna/prefs.toml", "lang = \"en\"\n");
    fill(&src, "etc/hostname", "not saved\n");
    let tar = build(&src).unwrap();
    let dst = scratch("dst");
    restore(&tar, &dst).unwrap();
    assert_eq!(fs::read_to_string(dst.join("etc/NetworkManager/system-connections/Casa.nmconnection")).unwrap(), "[wifi]\nssid=Casa\n");
    assert_eq!(fs::read_to_string(dst.join("root/.config/luna/prefs.toml")).unwrap(), "lang = \"en\"\n");
    assert!(!dst.join("etc/hostname").exists(), "a path outside the allowed set is never saved");
}

#[test]
fn an_old_archive_without_luna_prefs_opens() {
    let src = scratch("old");
    fill(&src, "var/lib/bluetooth/AA/info", "[General]\n");
    let tar = build(&src).unwrap();
    let dst = scratch("old-dst");
    restore(&tar, &dst).unwrap();
    assert!(dst.join("var/lib/bluetooth/AA/info").exists());
    assert!(!dst.join("root/.config/luna").exists());
}

#[test]
fn a_parent_path_is_refused_and_nothing_is_written() {
    let dst = scratch("dotdot");
    let good = raw_entry("var/lib/bluetooth/ok", EntryType::Regular, None, b"x");
    let bad = raw_entry("var/lib/bluetooth/../../../escape", EntryType::Regular, None, b"x");
    assert_eq!(restore(&archive(&[good, bad]), &dst), Err(VaultError::Refused));
    assert!(!dst.join("var/lib/bluetooth/ok").exists(), "a refused archive writes nothing");
}

#[test]
fn an_absolute_path_is_refused() {
    let dst = scratch("abs");
    let bad = raw_entry("/var/lib/bluetooth/evil", EntryType::Regular, None, b"x");
    assert_eq!(restore(&archive(&[bad]), &dst), Err(VaultError::Refused));
}

#[test]
fn a_path_outside_the_allowed_set_is_refused() {
    let dst = scratch("outside");
    let bad = raw_entry("etc/shadow", EntryType::Regular, None, b"x");
    assert_eq!(restore(&archive(&[bad]), &dst), Err(VaultError::Refused));
    assert!(!dst.join("etc/shadow").exists());
}

#[test]
fn a_device_file_is_refused() {
    let dst = scratch("dev");
    let bad = raw_entry("var/lib/bluetooth/null", EntryType::Char, None, b"");
    assert_eq!(restore(&archive(&[bad]), &dst), Err(VaultError::Refused));
}

#[test]
fn a_hard_link_is_refused() {
    let dst = scratch("hard");
    let bad = raw_entry("var/lib/bluetooth/link", EntryType::Link, Some("/etc/shadow"), b"");
    assert_eq!(restore(&archive(&[bad]), &dst), Err(VaultError::Refused));
}

#[test]
fn a_symlink_is_refused_even_when_it_stays_inside_its_prefix() {
    // None of the four trees needs a link, so every symlink refuses the archive, and nothing is written from it.
    let dst = scratch("link");
    let file = raw_entry("root/.config/luna/a", EntryType::Regular, None, b"v");
    let inside = raw_entry("root/.config/luna/b", EntryType::Symlink, Some("a"), b"");
    assert_eq!(restore(&archive(&[file, inside]), &dst), Err(VaultError::Refused));
    assert!(!dst.join("root/.config/luna/a").exists(), "the refusal comes before any write");
    let escape = raw_entry("root/.config/luna/x", EntryType::Symlink, Some("../../../../../etc/shadow"), b"");
    assert_eq!(restore(&archive(&[escape]), &dst), Err(VaultError::Refused));
    let absolute = raw_entry("root/.config/luna/y", EntryType::Symlink, Some("/etc/shadow"), b"");
    assert_eq!(restore(&archive(&[absolute]), &dst), Err(VaultError::Refused));
}

#[test]
fn a_save_with_a_symlink_in_an_allowed_tree_is_refused() {
    // The save checks what it built: an archive restore would refuse is never written.
    let src = scratch("save-link");
    fill(&src, "root/.config/luna/prefs.toml", "lang = \"en\"\n");
    std::os::unix::fs::symlink("prefs.toml", src.join("root/.config/luna/alias")).unwrap();
    assert_eq!(build(&src).map(|_| ()), Err(VaultError::Refused));
}

#[test]
fn a_write_never_follows_a_link_already_in_the_root() {
    let dst = scratch("planted");
    fs::create_dir_all(dst.join("var/lib")).unwrap();
    let outside = scratch("planted-outside");
    std::os::unix::fs::symlink(&outside, dst.join("var/lib/bluetooth")).unwrap();
    let entry = raw_entry("var/lib/bluetooth/key", EntryType::Regular, None, b"x");
    assert_eq!(restore(&archive(&[entry]), &dst), Err(VaultError::Refused));
    assert!(!outside.join("key").exists());
}

#[test]
fn a_damaged_archive_is_a_wrong_password_answer() {
    let dst = scratch("damaged");
    assert_eq!(restore(b"not a tar at all, just some bytes that fill more than one block of the input here............................................................................................................................................................................................................................................................................................................................................................................................................................", &dst), Err(VaultError::WrongPassword));
}

#[test]
fn special_mode_bits_from_the_archive_are_dropped() {
    use std::os::unix::fs::PermissionsExt;
    let dst = scratch("modes");
    // A regular file whose header asks for mode 04755 (setuid), with its checksum fixed by hand.
    let mut setuid = raw_entry("var/lib/bluetooth/suid", EntryType::Regular, None, b"x");
    setuid[100..108].copy_from_slice(b"0004755\0");
    setuid[148..156].copy_from_slice(b"        ");
    let sum: u32 = setuid[..512].iter().map(|b| *b as u32).sum();
    setuid[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    let mut bytes = setuid;
    bytes.extend_from_slice(&[0u8; 1024]);
    restore(&bytes, &dst).unwrap();
    let mode = fs::metadata(dst.join("var/lib/bluetooth/suid")).unwrap().permissions().mode() & 0o7777;
    assert_eq!(mode & 0o7000, 0, "no setuid, setgid or sticky bit");
    assert_eq!(mode & 0o022, 0, "no group or other write bit");
}
