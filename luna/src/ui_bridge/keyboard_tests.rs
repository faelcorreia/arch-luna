//! Tests of what the drawing bridge hands Slint for the virtual keyboard's text (item 62): a password is bullets until
//! the show key reveals it, and the text is bullets again when it is hidden; a closed keyboard gives nothing.

use super::keyboard_text;
use crate::core::{Action, KeyKind, Keyboard, Mode, Purpose};

/// The key with this kind on the current page, as the controller would reach it (same walk as the core's tests).
fn go_to(kb: &mut Keyboard, kind: KeyKind) {
    let index = kb.keys().iter().position(|k| k.kind == kind).expect("key on this page");
    while kb.focus() != index {
        let cur = kb.keys()[kb.focus()];
        let target = kb.keys()[index];
        if cur.row == target.row {
            kb.apply(if target.col > cur.col { Action::Right } else { Action::Left });
        } else {
            kb.apply(if target.row > cur.row { Action::Down } else { Action::Up });
        }
    }
}

/// A password keyboard with `text` typed on it, the caret at its end.
fn password(text: &str) -> Keyboard {
    let mut kb = Keyboard::new(Purpose::VaultOpen, Mode::Password, 64);
    for c in text.chars() {
        go_to(&mut kb, KeyKind::Char(c));
        kb.apply(Action::Accept);
    }
    kb
}

fn toggle_show(kb: &mut Keyboard) {
    go_to(kb, KeyKind::Show);
    kb.apply(Action::Accept);
}

fn joined(texts: (String, String)) -> String {
    format!("{}{}", texts.0, texts.1)
}

#[test]
fn a_hidden_password_reaches_slint_as_bullets_only() {
    let kb = password("secret");
    let texts = joined(keyboard_text(Some(&kb)));
    assert_eq!(texts, "•".repeat(6));
    assert!(!texts.contains("secret"));
}

#[test]
fn a_shown_password_is_text_and_hidden_again_it_is_bullets_again() {
    let mut kb = password("secret");
    toggle_show(&mut kb);
    assert_eq!(joined(keyboard_text(Some(&kb))), "secret");
    toggle_show(&mut kb);
    let texts = joined(keyboard_text(Some(&kb)));
    assert_eq!(texts, "•".repeat(6));
    assert!(!texts.contains("secret"));
}

#[test]
fn a_closed_keyboard_gives_no_text_to_slint() {
    assert_eq!(keyboard_text(None), (String::new(), String::new()));
}
