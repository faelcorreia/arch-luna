//! Catalog check of item 26: every language of `config::LANGS` has a `luna.po` in `luna/i18n/<code>/LC_MESSAGES/`
//! and every source string has a non-empty translation there. No gettext tools are needed: the parser below reads
//! the plain `.po` these catalogs use (one `msgid`/`msgstr` per entry, no plural forms).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

const I18N: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/i18n");

fn catalog_path(code: &str) -> PathBuf {
    PathBuf::from(I18N).join(code).join("LC_MESSAGES").join("luna.po")
}

/// One `.po` as `msgid -> msgstr`; the header (`msgid ""`) and the comments are left out.
fn parse_po(text: &str) -> BTreeMap<String, String> {
    let mut entries = BTreeMap::new();
    let mut id = String::new();
    let mut tr = String::new();
    let mut field: Option<char> = None;
    let mut open = false;
    let flush = |entries: &mut BTreeMap<String, String>, id: &mut String, tr: &mut String, open: &mut bool| {
        if *open && !id.is_empty() {
            entries.insert(std::mem::take(id), std::mem::take(tr));
        }
        id.clear();
        tr.clear();
        *open = false;
    };
    for line in text.lines() {
        let line = line.trim_end();
        if line.trim().is_empty() {
            flush(&mut entries, &mut id, &mut tr, &mut open);
            field = None;
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("msgid ") {
            flush(&mut entries, &mut id, &mut tr, &mut open);
            id = unquote(rest);
            open = true;
            field = Some('i');
        } else if let Some(rest) = line.strip_prefix("msgstr ") {
            tr = unquote(rest);
            field = Some('s');
        } else if line.starts_with('"') {
            match field {
                Some('i') => id.push_str(&unquote(line)),
                Some('s') => tr.push_str(&unquote(line)),
                _ => {}
            }
        } else if line.starts_with("msgid_plural") || line.starts_with("msgstr[") {
            panic!("plural entry in the catalog: {line}");
        }
    }
    flush(&mut entries, &mut id, &mut tr, &mut open);
    entries
}

/// The text of a quoted PO string, with the escapes gettext uses.
fn unquote(quoted: &str) -> String {
    let body = quoted.trim().trim_start_matches('"').trim_end_matches('"');
    let mut out = String::new();
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn catalogs() -> BTreeMap<String, BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for code in luna::config::LANGS {
        let path = catalog_path(code);
        let text = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{}: {e} (item 26: every language needs a catalog)", path.display()));
        out.insert(code.to_string(), parse_po(&text));
    }
    out
}

#[test]
fn the_core_and_the_config_keep_the_same_language_list() {
    assert_eq!(luna::config::LANGS, luna::core::LANGS, "selector order and prefs validation must agree");
    assert_eq!(luna::config::LANGS.len(), luna::config::LANG_NAMES.len());
}

#[test]
fn every_language_directory_is_one_of_langs() {
    let known: BTreeSet<&str> = luna::config::LANGS.iter().copied().collect();
    for entry in fs::read_dir(I18N).expect("luna/i18n") {
        let entry = entry.expect("luna/i18n entry");
        if entry.file_type().expect("file type").is_dir() {
            let name = entry.file_name().to_string_lossy().into_owned();
            assert!(known.contains(name.as_str()), "luna/i18n/{name} is not in config::LANGS");
        }
    }
}

#[test]
fn every_language_has_every_string() {
    let all = catalogs();
    let source: BTreeSet<String> = all.values().flat_map(|m| m.keys().cloned()).collect();
    assert!(!source.is_empty(), "the catalogs are empty");
    let mut broken = Vec::new();
    for (code, entries) in &all {
        let missing: Vec<&str> = source.iter().filter(|id| !entries.contains_key(*id)).map(String::as_str).collect();
        let empty: Vec<&str> = source
            .iter()
            .filter(|id| entries.get(*id).is_some_and(String::is_empty))
            .map(String::as_str)
            .collect();
        if !missing.is_empty() {
            broken.push(format!("{code}: {} missing, first: {:?}", missing.len(), &missing[..missing.len().min(3)]));
        }
        if !empty.is_empty() {
            broken.push(format!("{code}: {} empty, first: {:?}", empty.len(), &empty[..empty.len().min(3)]));
        }
    }
    assert!(broken.is_empty(), "untranslated strings (item 26):\n{}", broken.join("\n"));
}

#[test]
fn the_english_catalog_is_the_source_text() {
    let all = catalogs();
    let en = &all["en"];
    let wrong: Vec<&str> = en.iter().filter(|(id, tr)| id != tr).map(|(id, _)| id.as_str()).collect();
    assert!(wrong.is_empty(), "en must repeat the msgid, first: {:?}", &wrong[..wrong.len().min(3)]);
}

#[test]
fn the_critical_screens_have_a_context_comment() {
    for code in luna::config::LANGS {
        let text = fs::read_to_string(catalog_path(code)).expect("catalog");
        for msgid in [
            "Enter the password to open your saved settings",
            "Delete saved settings?",
            "Power off?",
        ] {
            let at = text
                .find(&format!("msgid \"{msgid}\""))
                .unwrap_or_else(|| panic!("{code}: msgid missing: {msgid}"));
            let before = &text[..at];
            let last_entry = before.rsplit("\n\n").next().unwrap_or("");
            assert!(
                last_entry.lines().any(|l| l.starts_with("#.")),
                "{code}: the reviewers' context comment (#.) is missing above {msgid:?}"
            );
        }
    }
}
