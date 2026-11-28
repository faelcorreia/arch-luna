//! Tests of the virtual keyboard state (`keyboard.rs`).

use super::*;

fn open(mode: Mode, max_len: usize) -> Keyboard {
    Keyboard::new(Purpose::AddHost, mode, max_len)
}

/// The key with this kind on the current page, as the controller would reach it.
fn go_to(kb: &mut Keyboard, kind: KeyKind) {
    let index = kb.keys().iter().position(|k| k.kind == kind).expect("key on this page");
    while kb.focus() != index {
        // Same row first, then up or down; enough for these tests.
        let cur = kb.keys()[kb.focus()];
        let target = kb.keys()[index];
        if cur.row == target.row {
            kb.apply(if target.col > cur.col { Action::Right } else { Action::Left });
        } else {
            kb.apply(if target.row > cur.row { Action::Down } else { Action::Up });
        }
    }
}

#[test]
fn accept_types_the_key_under_the_cursor() {
    let mut kb = open(Mode::Text, 10);
    assert_eq!(kb.keys()[kb.focus()].kind, KeyKind::Char('q'));
    kb.apply(Action::Accept);
    assert_eq!(kb.text(), "q");
}

#[test]
fn d_pad_moves_the_key_and_stays_on_its_row() {
    let mut kb = open(Mode::Text, 10);
    kb.apply(Action::Left);
    assert_eq!(kb.keys()[kb.focus()].kind, KeyKind::Char('q'), "left of the first key stays");
    kb.apply(Action::Right);
    kb.apply(Action::Right);
    assert_eq!(kb.keys()[kb.focus()].kind, KeyKind::Char('e'));
    kb.apply(Action::Down);
    assert_eq!(kb.keys()[kb.focus()].kind, KeyKind::Char('d'), "down from e (col 4) is d (col 4)");
    kb.apply(Action::Up);
    kb.apply(Action::Up);
    assert_eq!(kb.keys()[kb.focus()].row, 0, "up never leaves the page");
}

#[test]
fn shift_toggles_upper_case_on_letters_only() {
    let mut kb = open(Mode::Text, 10);
    kb.apply(Action::Shift);
    go_to(&mut kb, KeyKind::Char('Q'));
    kb.apply(Action::Accept);
    assert_eq!(kb.text(), "Q");
    go_to(&mut kb, KeyKind::ToSymbols);
    kb.apply(Action::Accept);
    kb.apply(Action::Shift);
    assert!(kb.upper, "the symbols page keeps the upper case flag and ignores shift");
}

#[test]
fn space_and_delete_edit_the_text_at_the_caret() {
    let mut kb = open(Mode::Text, 10);
    kb.apply(Action::Accept); // q
    kb.apply(Action::Space);
    kb.apply(Action::Accept); // q again
    assert_eq!(kb.text(), "q q");
    kb.apply(Action::Back);
    assert_eq!(kb.text(), "q ");
    kb.apply(Action::TabPrev); // caret before the space
    kb.apply(Action::Back); // erases the first q
    assert_eq!(kb.text(), " ");
    kb.apply(Action::Back);
    kb.apply(Action::Back);
    assert_eq!(kb.text(), " ", "delete at the start does nothing");
}

#[test]
fn caret_is_clamped_to_the_text() {
    let mut kb = open(Mode::Text, 10);
    kb.apply(Action::TabPrev);
    kb.apply(Action::Space);
    kb.apply(Action::TabNext);
    kb.apply(Action::TabNext);
    kb.apply(Action::Space);
    assert_eq!(kb.text(), "  ");
    assert_eq!(kb.display(), ("  ".to_string(), String::new()));
}

#[test]
fn the_limit_refuses_extra_text() {
    let mut kb = open(Mode::Text, 3);
    for _ in 0..5 {
        kb.apply(Action::Accept);
    }
    assert_eq!(kb.text(), "qqq");
    assert_eq!(kb.insert('x'), false);
}

#[test]
fn accent_is_one_shot_and_returns_to_letters() {
    let mut kb = open(Mode::Text, 10);
    go_to(&mut kb, KeyKind::ToAccents);
    kb.apply(Action::Accept);
    assert_eq!(kb.layer, Layer::Accents);
    kb.apply(Action::Accept); // á
    assert_eq!(kb.text(), "á");
    assert_eq!(kb.layer, Layer::Letters);
}

#[test]
fn password_is_hidden_until_shown() {
    let mut kb = open(Mode::Password, 10);
    kb.apply(Action::Accept);
    kb.apply(Action::Accept);
    assert_eq!(kb.display(), ("••".to_string(), String::new()));
    go_to(&mut kb, KeyKind::Show);
    kb.apply(Action::Accept);
    assert_eq!(kb.display(), ("qq".to_string(), String::new()));
}

#[test]
fn ip_starts_on_the_digits_and_has_the_dot() {
    let mut kb = open(Mode::Ip, 253);
    assert_eq!(kb.keys()[kb.focus()].kind, KeyKind::Char('1'));
    go_to(&mut kb, KeyKind::Char('.'));
    kb.apply(Action::Accept);
    assert_eq!(kb.text(), ".");
}

#[test]
fn menu_confirms_with_the_text_and_cancel_closes() {
    let mut kb = open(Mode::Ip, 253);
    kb.apply(Action::Accept);
    assert_eq!(kb.apply(Action::Menu), Some(Done::Confirm("1".to_string())));
    go_to(&mut kb, KeyKind::Cancel);
    assert_eq!(kb.apply(Action::Accept), Some(Done::Cancel));
}

#[test]
fn typing_refuses_control_characters() {
    let mut kb = open(Mode::Text, 10);
    assert!(!kb.insert('\n'));
    assert!(kb.insert('ç'));
    assert_eq!(kb.text(), "ç");
}

#[test]
fn physical_enter_confirms_like_start_and_types_nothing() {
    let mut kb = open(Mode::Text, 10);
    kb.apply(Action::Accept); // q
    assert_eq!(kb.apply(Action::Submit), Some(Done::Confirm("q".to_string())));
    assert_eq!(kb.text(), "q", "Enter does not type the key under the cursor");
}
