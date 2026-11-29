//! The support logs on the boot stick (item 41): `luna-logs/<AAAAMMDD-HHMMSS>.txt`, written when a Moonlight failure
//! asks for it (`Request::SupportLog`, at most one every `MIN_GAP`) or when the Luna loop gives up (`luna --save-log`).
//! The folder keeps `MAX_FILES` files (the oldest go first) and each file is at most `MAX_BYTES`. The rules here are
//! pure (`due`, `to_delete`, `cap`, `file_name`); the log tails it writes are scrubbed at the source (`net::log_tail`,
//! `diag/redact.rs`). The write goes through `vault::owner::with_stick` (the same mount
//! and locator as the vault and the report). Tests in `diag/support/tests.rs`.

use crate::adapters::vault::{owner, locate::Roots};
use crate::core::VaultError;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

/// The folder at the root of the boot stick.
pub const DIR: &str = "luna-logs";
pub const MAX_FILES: usize = 20;
pub const MAX_BYTES: usize = 256 * 1024;
/// At most one automatic log this often: a host that keeps failing does not fill the stick.
pub const MIN_GAP: Duration = Duration::from_secs(30);

/// Whether an automatic log may be written now, given the last one (None: none yet).
pub fn due(last: Option<Instant>, now: Instant) -> bool {
    last.is_none_or(|t| now.saturating_duration_since(t) >= MIN_GAP)
}

/// The file name of a log stamped `stamp` (`AAAAMMDD-HHMMSS`, which sorts in time order).
pub fn file_name(stamp: &str) -> String {
    format!("{stamp}.txt")
}

/// The names to delete before a new file is written, so that the folder keeps at most `MAX_FILES` after it. Only
/// `.txt` files count; the oldest by name go first.
pub fn to_delete(mut names: Vec<String>) -> Vec<String> {
    names.retain(|n| n.ends_with(".txt"));
    names.sort();
    let drop = names.len().saturating_sub(MAX_FILES - 1);
    names.truncate(drop);
    names
}

/// The bytes to write: the text whole when it fits in `MAX_BYTES`, else its end, after a line that says it was cut
/// (the newest lines are the ones that matter). Cut on a character boundary.
pub fn cap(text: &str) -> Vec<u8> {
    if text.len() <= MAX_BYTES {
        return text.as_bytes().to_vec();
    }
    const MARK: &str = "[... cut to fit 256 KiB ...]\n";
    let mut start = text.len() - (MAX_BYTES - MARK.len());
    while !text.is_char_boundary(start) {
        start += 1;
    }
    format!("{MARK}{}", &text[start..]).into_bytes()
}

/// Writes `body` as the log `stamp` in `luna-logs/` on the located stick, after the rotation. No storage is
/// `Unavailable` (PXE writes nothing).
pub fn write(moon_usb: &str, roots: &Roots, stamp: &str, body: &str) -> Result<(), VaultError> {
    owner::with_stick(moon_usb, roots, |mount| store(mount, stamp, body))
}

/// The folder work on a mounted stick: `luna-logs/` is made, the oldest files go by `to_delete`, then the new log.
pub fn store(mount: &Path, stamp: &str, body: &str) -> Result<(), VaultError> {
    let folder = mount.join(DIR);
    fs::create_dir_all(&folder).map_err(|_| VaultError::Io)?;
    let names = fs::read_dir(&folder)
        .map_err(|_| VaultError::Io)?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    for name in to_delete(names) {
        fs::remove_file(folder.join(name)).map_err(|_| VaultError::Io)?;
    }
    write_file(&folder, &file_name(stamp), &cap(body))
}

fn write_file(folder: &Path, name: &str, bytes: &[u8]) -> Result<(), VaultError> {
    let mut file = fs::File::create(folder.join(name)).map_err(|_| VaultError::Io)?;
    file.write_all(bytes).map_err(|_| VaultError::Io)?;
    file.sync_all().map_err(|_| VaultError::Io)?;
    fs::File::open(folder).and_then(|d| d.sync_all()).map_err(|_| VaultError::Io)
}

#[cfg(test)]
mod tests;
