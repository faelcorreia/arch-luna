//! The `bitrate` key of `Moonlight.conf` (item 22, Settings > Bitrate). Auto (0) removes the key, so Moonlight computes
//! its default from the resolution and fps; 20, 40, 80 and 150 Mbps write `bitrate=<kbps>` in `[General]`. The
//! Moonlight owner writes it (`Request::SetBitrate`), between streams: its queue runs one job at a time. The pattern
//! is `vault/pad_keys.rs`: pure text in, text out, and `apply` rewrites the one file (`.tmp`, then rename).

use std::fs;
use std::io;
use std::path::Path;

const SECTION: &str = "[General]";
const KEY: &str = "bitrate";

/// The text with `bitrate` set to `mbps` in `[General]` (0 = Auto: the key is removed). Every old line of the key in
/// that section is dropped; other keys and other sections stay as they are. A `[General]` header is added when a
/// bitrate is set and the file has none.
pub fn with_bitrate(text: &str, mbps: u32) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let header = match lines.iter().position(|l| l.trim() == SECTION) {
        Some(i) => Some(i),
        None if mbps == 0 => None,
        None => {
            lines.push(SECTION.to_string());
            Some(lines.len() - 1)
        }
    };
    if let Some(h) = header {
        let mut i = h + 1;
        while i < lines.len() && !lines[i].trim_start().starts_with('[') {
            if is_bitrate(&lines[i]) {
                lines.remove(i);
            } else {
                i += 1;
            }
        }
        if mbps > 0 {
            lines.insert(h + 1, format!("{KEY}={}", mbps * 1000));
        }
    }
    if lines.is_empty() {
        return String::new();
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

fn is_bitrate(line: &str) -> bool {
    line.split_once('=').is_some_and(|(key, _)| key.trim() == KEY)
}

/// Sets the key in `conf` (the `Moonlight.conf` path; `None` without HOME, nothing to write). A missing file is only
/// created when a bitrate is set; with Auto it is left alone. Nothing is written when the text does not change.
pub fn apply(conf: Option<&Path>, mbps: u32) -> io::Result<()> {
    let Some(path) = conf else {
        return Ok(());
    };
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound && mbps == 0 => return Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let fixed = with_bitrate(&text, mbps);
    if fixed == text {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("conf.tmp");
    fs::write(&tmp, &fixed)?;
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bitrate_is_added_under_general() {
        assert_eq!(with_bitrate("[General]\nwidth=3840\n", 150), "[General]\nbitrate=150000\nwidth=3840\n");
    }

    #[test]
    fn a_new_bitrate_replaces_the_old_line() {
        assert_eq!(with_bitrate("[General]\nbitrate=150000\nfps=60\n", 20), "[General]\nbitrate=20000\nfps=60\n");
    }

    #[test]
    fn auto_removes_the_key() {
        assert_eq!(with_bitrate("[General]\nbitrate=80000\nfps=60\n", 0), "[General]\nfps=60\n");
    }

    #[test]
    fn other_sections_keep_their_bitrate_lines() {
        assert_eq!(
            with_bitrate("[General]\nfps=60\n[Other]\nbitrate=5\n", 40),
            "[General]\nbitrate=40000\nfps=60\n[Other]\nbitrate=5\n"
        );
        assert_eq!(with_bitrate("[Other]\nbitrate=5\n", 0), "[Other]\nbitrate=5\n");
    }

    #[test]
    fn auto_with_no_key_and_no_section_adds_nothing() {
        assert_eq!(with_bitrate("fps=60\n", 0), "fps=60\n");
        assert_eq!(with_bitrate("", 0), "");
    }

    #[test]
    fn a_file_without_a_general_section_gets_one() {
        assert_eq!(with_bitrate("fps=60\n", 80), "fps=60\n[General]\nbitrate=80000\n");
    }

    #[test]
    fn apply_creates_changes_and_removes_the_key_in_the_file() {
        let root = std::env::temp_dir().join(format!("luna-bitrate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let path = root.join("root/.config/Moonlight Game Streaming Project/Moonlight.conf");
        let keep = "[General]\nwidth=3840\nheight=2160\nfps=60\nvideocfg=2\n\n[hosts]\n1\\hostname=PC\n";

        // Auto with no file: nothing is created.
        apply(Some(&path), 0).unwrap();
        assert!(!path.exists());

        // Create: the file gets the key, the rest of the file as it was.
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, keep).unwrap();
        apply(Some(&path), 150).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), keep.replacen("[General]\n", "[General]\nbitrate=150000\n", 1));

        // Change: only the key's value moves.
        apply(Some(&path), 20).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), keep.replacen("[General]\n", "[General]\nbitrate=20000\n", 1));

        // Auto: the key goes, every other line stays.
        apply(Some(&path), 0).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), keep);
        assert!(!path.with_extension("conf.tmp").exists(), "the .tmp is gone after the rename");

        // No conf path (no HOME): nothing to do, no error.
        apply(None, 80).unwrap();
        let _ = fs::remove_dir_all(&root);
    }
}
