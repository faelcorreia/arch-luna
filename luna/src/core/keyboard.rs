//! Virtual keyboard: the text being typed, its layer, and the key the controller is on. A shared component: the
//! purpose says which field it fills, the mode how the text is shown and where it starts. Pure: a key that closes
//! it returns `Done` (the text, or a cancel), and `nav` decides what that means. Pages are in `keyboard/layout.rs`.

mod layout;

pub use layout::{Key, KeyKind, Layer};

use super::types::{Action, NetField};
use super::Core;

/// The field the keyboard fills. `nav` says what the text does with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// "Add host by IP": a valid address goes on to the pairing.
    AddHost,
    /// Name of a hidden Wi-Fi network: a valid name goes on to its password.
    WifiHidden,
    /// Password of a Wi-Fi network (the network is in `network.rs`'s pending target).
    WifiPassword,
    /// A field of the Manual IP or Manual DNS form (`netconf`).
    NetField(NetField),
    /// The password that opens the saved settings on the first screen (`vault/boot.rs`).
    VaultOpen,
    /// A new password for the saved settings, typed first (`vault/save.rs`).
    VaultNew,
    /// The same new password again.
    VaultRepeat,
    /// The current password, to save with one the session does not hold (checked first).
    VaultCurrent,
}

/// How the text is shown and where the keyboard starts. `Password` hides the text until the show key is pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Plain text (the name of a hidden Wi-Fi network).
    Text,
    Password,
    /// IPv4, IPv6 or a host name: starts on the symbols and digits page, letters one key away.
    Ip,
}

/// What closing the keyboard hands back. `Confirm` carries the text as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Done {
    Confirm(String),
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keyboard {
    purpose: Purpose,
    mode: Mode,
    layer: Layer,
    upper: bool,
    shown: bool,
    text: Vec<char>,
    /// Caret in the text, `0..=text.len()`.
    cursor: usize,
    max_len: usize,
    /// Index in `keys()` of the key the controller is on.
    key: usize,
    /// The last confirm was refused (the text is not valid for the purpose); cleared by the next edit.
    invalid: bool,
}

impl Drop for Keyboard {
    /// The text is wiped when the keyboard closes: a password is typed here. (`Done::Confirm` copies it into a
    /// `Secret` first, which wipes its own copy; a `SharedString` the drawing layer made from a key is a copy Luna
    /// cannot wipe, see ARCH.md.)
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.text);
    }
}

impl Core {
    pub fn keyboard(&self) -> Option<&Keyboard> {
        self.keyboard.as_ref()
    }

    pub(super) fn keyboard_open(&self) -> bool {
        self.keyboard.is_some()
    }

    pub(super) fn open_keyboard(&mut self, purpose: Purpose, mode: Mode, max_len: usize) {
        self.keyboard = Some(Keyboard::new(purpose, mode, max_len));
    }

    /// Opens the keyboard with the field's current text in it, the caret at its end.
    pub(super) fn open_keyboard_with(&mut self, purpose: Purpose, mode: Mode, max_len: usize, text: &str) {
        let mut kb = Keyboard::new(purpose, mode, max_len);
        kb.text = text.chars().take(max_len).collect();
        kb.cursor = kb.text.len();
        self.keyboard = Some(kb);
    }

    pub(super) fn close_keyboard(&mut self) {
        self.keyboard = None;
    }

    /// Applies an intent to the open keyboard. `Some` when it closes (confirm or cancel).
    pub(super) fn apply_keyboard(&mut self, action: Action) -> Option<Done> {
        self.keyboard.as_mut()?.apply(action)
    }

    pub(super) fn mark_keyboard_invalid(&mut self) {
        if let Some(kb) = self.keyboard.as_mut() {
            kb.invalid = true;
        }
    }

    /// Physical keyboard: printable text goes into the field, the same as the keys do.
    pub fn type_text(&mut self, text: &str) {
        if let Some(kb) = self.keyboard.as_mut() {
            for c in text.chars() {
                kb.insert(c);
            }
        }
    }
}

impl Keyboard {
    /// A closed-by-default keyboard for a field; the drawing bridge's tests build one this way.
    pub fn new(purpose: Purpose, mode: Mode, max_len: usize) -> Keyboard {
        let layer = if mode == Mode::Ip { Layer::Symbols } else { Layer::Letters };
        Keyboard {
            purpose,
            mode,
            layer,
            upper: false,
            shown: false,
            text: Vec::new(),
            cursor: 0,
            max_len,
            key: 0,
            invalid: false,
        }
    }

    pub fn purpose(&self) -> Purpose {
        self.purpose
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn shown(&self) -> bool {
        self.shown
    }

    pub fn invalid(&self) -> bool {
        self.invalid
    }

    /// The text as typed.
    pub fn text(&self) -> String {
        self.text.iter().collect()
    }

    /// The keys of the current page, in the order `focus` indexes them.
    pub fn keys(&self) -> Vec<Key> {
        layout::keys(self.layer, self.upper, self.mode == Mode::Password)
    }

    /// Index in `keys()` of the key the controller is on.
    pub fn focus(&self) -> usize {
        self.key
    }

    /// The text before and after the caret, as shown. A password is bullets until the show key reveals it.
    pub fn display(&self) -> (String, String) {
        let show = |s: &[char]| -> String {
            if self.mode == Mode::Password && !self.shown {
                "•".repeat(s.len())
            } else {
                s.iter().collect()
            }
        };
        (show(&self.text[..self.cursor]), show(&self.text[self.cursor..]))
    }

    pub fn apply(&mut self, action: Action) -> Option<Done> {
        match action {
            Action::Up => self.move_row(-1),
            Action::Down => self.move_row(1),
            Action::Left => self.step(-1),
            Action::Right => self.step(1),
            Action::Accept => return self.press(),
            // Start and Enter confirm the text; Enter never types a key (that is Accept on the controller).
            Action::Menu | Action::Submit => return Some(Done::Confirm(self.text())),
            Action::Back => self.delete(),
            Action::TabPrev => self.caret(-1),
            Action::TabNext => self.caret(1),
            Action::Space => {
                self.insert(' ');
            }
            Action::Shift => {
                if self.layer != Layer::Symbols {
                    self.upper = !self.upper;
                }
            }
        }
        None
    }

    /// Up/down: the key of the next row whose centre is nearest to the centre of this one.
    fn move_row(&mut self, dir: i32) {
        let keys = self.keys();
        let Some(cur) = keys.get(self.key).copied() else { return };
        let target = cur.row as i32 + dir;
        let centre = |k: &Key| (2 * k.col + k.span) as i32;
        let best = keys
            .iter()
            .enumerate()
            .filter(|(_, k)| k.row as i32 == target)
            .min_by_key(|(_, k)| (centre(k) - centre(&cur)).abs());
        if let Some((i, _)) = best {
            self.key = i;
        }
    }

    /// Left/right: the previous or next key of the same row.
    fn step(&mut self, dir: i32) {
        let keys = self.keys();
        let Some(cur) = keys.get(self.key).copied() else { return };
        let next = self.key as i32 + dir;
        if next < 0 {
            return;
        }
        if keys.get(next as usize).is_some_and(|k| k.row == cur.row) {
            self.key = next as usize;
        }
    }

    /// Left/right on the bumpers: the caret in the text, clamped to its ends.
    fn caret(&mut self, dir: i32) {
        let next = self.cursor as i32 + dir;
        self.cursor = next.clamp(0, self.text.len() as i32) as usize;
    }

    /// Accept: the key the controller is on does its job.
    fn press(&mut self) -> Option<Done> {
        let kind = self.keys().get(self.key)?.kind;
        match kind {
            KeyKind::Char(c) => {
                self.insert(c);
                if self.layer == Layer::Accents {
                    // One accent, then back to the letters.
                    self.set_layer(Layer::Letters);
                }
            }
            KeyKind::Space => {
                self.insert(' ');
            }
            KeyKind::ToLetters => self.set_layer(Layer::Letters),
            KeyKind::ToSymbols => self.set_layer(Layer::Symbols),
            KeyKind::ToAccents => self.set_layer(Layer::Accents),
            KeyKind::Show => self.shown = !self.shown,
            KeyKind::Delete => self.delete(),
            KeyKind::Cancel => return Some(Done::Cancel),
            KeyKind::Confirm => return Some(Done::Confirm(self.text())),
        }
        None
    }

    fn set_layer(&mut self, layer: Layer) {
        self.layer = layer;
        self.key = 0;
    }

    /// Inserts at the caret. Control characters and text past the limit are refused.
    fn insert(&mut self, c: char) -> bool {
        if c.is_control() || self.text.len() >= self.max_len {
            return false;
        }
        self.text.insert(self.cursor, c);
        self.cursor += 1;
        self.invalid = false;
        true
    }

    /// Erases the character before the caret.
    fn delete(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            self.text.remove(self.cursor);
            self.invalid = false;
        }
    }
}

#[cfg(test)]
mod tests;
