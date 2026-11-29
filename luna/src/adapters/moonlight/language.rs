//! The `language` key of `Moonlight.conf` (item 26): the language chosen in Luna, mapped to the `Language` enum of
//! moonlight-qt (`app/settings/streamingpreferences.h`, master, read on 2026-11-29), so Moonlight's own warnings and
//! dialogs follow the choice. The enum is 0-based: `LANG_AUTO`, `LANG_EN`, `LANG_FR`, `LANG_ZH_CN`, `LANG_DE`,
//! `LANG_NB_NO`, `LANG_RU`, `LANG_ES`, `LANG_JA`, `LANG_VI`, `LANG_TH`, `LANG_KO`, `LANG_HU`, `LANG_NL`, `LANG_SV`,
//! `LANG_TR`, `LANG_UK`, `LANG_ZH_TW`, `LANG_PT`, `LANG_PT_BR`, `LANG_EL`, `LANG_IT`, `LANG_HI`, `LANG_PL`, ...
//! The Moonlight owner writes it (`Request::SetLanguage`), between streams: its queue runs one job at a time. The
//! pattern is `bitrate.rs`: pure text in, text out, and `apply` rewrites the one file (`.tmp`, then rename).

use std::fs;
use std::io;
use std::path::Path;

const SECTION: &str = "[General]";
const KEY: &str = "language";

/// The moonlight-qt `Language` value of each Luna code (`config::LANGS`). Not set or unknown is `LANG_EN` (1), what
/// the UI shows until a language is chosen.
pub fn moonlight_language(code: &str) -> u32 {
    match code {
        "pt_BR" => 19, // LANG_PT_BR
        "es" => 7,     // LANG_ES
        "ru" => 6,     // LANG_RU
        "de" => 4,     // LANG_DE
        "fr" => 2,     // LANG_FR
        "pl" => 23,    // LANG_PL
        "tr" => 15,    // LANG_TR
        _ => 1,        // LANG_EN
    }
}

/// The text with `language` set to `value` in `[General]`. Every old line of the key in that section is dropped;
/// other keys and other sections stay as they are. A `[General]` header is added when the file has none.
pub fn with_language(text: &str, value: u32) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let header = match lines.iter().position(|l| l.trim() == SECTION) {
        Some(i) => Some(i),
        None => {
            lines.push(SECTION.to_string());
            Some(lines.len() - 1)
        }
    };
    if let Some(h) = header {
        let mut i = h + 1;
        while i < lines.len() && !lines[i].trim_start().starts_with('[') {
            if is_language(&lines[i]) {
                lines.remove(i);
            } else {
                i += 1;
            }
        }
        lines.insert(h + 1, format!("{KEY}={value}"));
    }
    if lines.is_empty() {
        return String::new();
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

fn is_language(line: &str) -> bool {
    line.split_once('=').is_some_and(|(key, _)| key.trim() == KEY)
}

/// Sets the key in `conf` (the `Moonlight.conf` path; `None` without HOME, nothing to write). A missing file is
/// created when there is a path. Nothing is written when the text does not change.
pub fn apply(conf: Option<&Path>, code: &str) -> io::Result<()> {
    let Some(path) = conf else {
        return Ok(());
    };
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let fixed = with_language(&text, moonlight_language(code));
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
    fn each_luna_code_has_its_moonlight_value() {
        assert_eq!(moonlight_language("en"), 1);
        assert_eq!(moonlight_language("pt_BR"), 19);
        assert_eq!(moonlight_language("es"), 7);
        assert_eq!(moonlight_language("ru"), 6);
        assert_eq!(moonlight_language("de"), 4);
        assert_eq!(moonlight_language("fr"), 2);
        assert_eq!(moonlight_language("pl"), 23);
        assert_eq!(moonlight_language("tr"), 15);
        assert_eq!(moonlight_language(""), 1, "not set shows English");
        assert_eq!(moonlight_language("xx"), 1, "unknown shows English");
    }

    #[test]
    fn the_key_is_added_next_to_the_other_general_keys() {
        assert_eq!(with_language("[General]\nwidth=3840\n", 4), "[General]\nlanguage=4\nwidth=3840\n");
    }

    #[test]
    fn an_old_value_is_replaced_once() {
        assert_eq!(with_language("[General]\nlanguage=19\nfps=60\n", 6), "[General]\nlanguage=6\nfps=60\n");
        assert_eq!(with_language("[General]\nlanguage=19\nlanguage=19\n", 6), "[General]\nlanguage=6\n");
    }

    #[test]
    fn other_sections_keep_their_language_lines() {
        assert_eq!(
            with_language("[General]\nfps=60\n[Other]\nlanguage=5\n", 2),
            "[General]\nlanguage=2\nfps=60\n[Other]\nlanguage=5\n"
        );
    }

    #[test]
    fn a_file_without_a_general_section_gets_one() {
        assert_eq!(with_language("fps=60\n", 7), "fps=60\n[General]\nlanguage=7\n");
        assert_eq!(with_language("", 1), "[General]\nlanguage=1\n");
    }

    #[test]
    fn apply_creates_changes_and_keeps_the_rest_of_the_file() {
        let root = std::env::temp_dir().join(format!("luna-language-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let path = root.join("root/.config/Moonlight Game Streaming Project/Moonlight.conf");
        let keep = "[General]\nwidth=3840\nheight=2160\nfps=60\nvideocfg=2\n\n[hosts]\n1\\hostname=PC\n";

        // No file yet: the first choice creates it with the key.
        apply(Some(&path), "de").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "[General]\nlanguage=4\n");

        // The ISO's defaults get the key, the rest of the file as it was.
        fs::write(&path, keep).unwrap();
        apply(Some(&path), "pt_BR").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), keep.replacen("[General]\n", "[General]\nlanguage=19\n", 1));

        // A change: only the key's value moves; the hosts section is untouched.
        apply(Some(&path), "tr").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), keep.replacen("[General]\n", "[General]\nlanguage=15\n", 1));
        assert!(!path.with_extension("conf.tmp").exists(), "the .tmp is gone after the rename");

        // No conf path (no HOME): nothing to do, no error.
        apply(None, "fr").unwrap();
        let _ = fs::remove_dir_all(&root);
    }
}
