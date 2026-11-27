//! The two keys of `Moonlight.conf` that the overlay depends on (ARCH.md, item 16): `gamepadmouse=false` and
//! `backgroundgamepad=false`. `iso/build.sh` writes them. A restored vault brings back the saved file, which may have
//! been written without them, so the vault owner sets them again after every restore (`enforce`). Pure text in, text
//! out, except `enforce`, which reads and rewrites the one file.

use crate::core::VaultError;
use std::fs;
use std::io;
use std::path::Path;

/// The file, under the root (the same place `archive::ALLOWED` names).
const CONF_REL: &str = "root/.config/Moonlight Game Streaming Project/Moonlight.conf";
const KEYS: [(&str, &str); 2] = [("gamepadmouse", "false"), ("backgroundgamepad", "false")];

/// The text with both keys set to false in `[General]`: every old line of those keys in that section is dropped, and
/// the two lines are written right after the header (a `[General]` header is added when there is none).
pub fn with_pad_keys(text: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let header = match lines.iter().position(|l| l.trim() == "[General]") {
        Some(i) => i,
        None => {
            lines.push("[General]".to_string());
            lines.len() - 1
        }
    };
    let mut i = header + 1;
    while i < lines.len() && !lines[i].trim_start().starts_with('[') {
        if is_pad_key(&lines[i]) {
            lines.remove(i);
        } else {
            i += 1;
        }
    }
    for (n, (key, value)) in KEYS.iter().enumerate() {
        lines.insert(header + 1 + n, format!("{key}={value}"));
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

fn is_pad_key(line: &str) -> bool {
    line.split_once('=').is_some_and(|(key, _)| KEYS.iter().any(|(k, _)| *k == key.trim()))
}

/// Rewrites `root`'s `Moonlight.conf` when the two keys are not already set. A missing file is left alone (nothing to
/// fix). Written as `.tmp`, then renamed.
pub fn enforce(root: &Path) -> Result<(), VaultError> {
    let path = root.join(CONF_REL);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err(VaultError::Io),
    };
    let fixed = with_pad_keys(&text);
    if fixed == text {
        return Ok(());
    }
    let tmp = path.with_extension("conf.tmp");
    fs::write(&tmp, fixed).map_err(|_| VaultError::Io)?;
    fs::rename(&tmp, &path).map_err(|_| VaultError::Io)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_keys_are_added_under_general() {
        let text = "[General]\nwidth=3840\nfps=60\n";
        assert_eq!(with_pad_keys(text), "[General]\ngamepadmouse=false\nbackgroundgamepad=false\nwidth=3840\nfps=60\n");
    }

    #[test]
    fn keys_set_to_true_or_older_lines_are_replaced_and_other_sections_are_kept() {
        let text = "[General]\ngamepadmouse=true\nwidth=1\nbackgroundgamepad=true\n[Other]\ngamepadmouse=true\n";
        assert_eq!(
            with_pad_keys(text),
            "[General]\ngamepadmouse=false\nbackgroundgamepad=false\nwidth=1\n[Other]\ngamepadmouse=true\n"
        );
    }

    #[test]
    fn a_file_without_a_general_section_gets_one() {
        assert_eq!(with_pad_keys("fps=60\n"), "fps=60\n[General]\ngamepadmouse=false\nbackgroundgamepad=false\n");
    }

    #[test]
    fn a_fixed_file_is_unchanged() {
        let once = with_pad_keys("[General]\nfps=60\n");
        assert_eq!(with_pad_keys(&once), once);
    }

    #[test]
    fn enforce_rewrites_the_file_in_the_root() {
        let root = std::env::temp_dir().join(format!("luna-padkeys-{}", std::process::id()));
        let path = root.join(CONF_REL);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "[General]\nbackgroundgamepad=true\n").unwrap();
        enforce(&root).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("gamepadmouse=false") && text.contains("backgroundgamepad=false"), "{text}");
        assert!(!text.contains("=true"));
        let _ = fs::remove_dir_all(&root);
    }
}
