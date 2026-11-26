//! Keyboard pages: the keys of each layer and where each one sits on the 20-column grid. Pure data, no state.

/// The pages. `Letters` is the abc/ABC page; the upper case flag belongs to the keyboard, not to the layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Letters,
    Symbols,
    Accents,
}

/// What a key does. `code` is what the Slint side reads (`KeyItem.kind` in `ui/types.slint`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyKind {
    Char(char),
    Space,
    ToLetters,
    ToSymbols,
    ToAccents,
    Show,
    Delete,
    Cancel,
    Confirm,
}

impl KeyKind {
    pub fn code(self) -> i32 {
        match self {
            KeyKind::Char(_) => 0,
            KeyKind::Space => 1,
            KeyKind::ToLetters => 2,
            KeyKind::ToSymbols => 3,
            KeyKind::ToAccents => 4,
            KeyKind::Show => 5,
            KeyKind::Delete => 6,
            KeyKind::Cancel => 7,
            KeyKind::Confirm => 8,
        }
    }
}

/// A key on the grid: `row` (0 is the top), `col` and `span` in columns of the 20-column grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pub kind: KeyKind,
    pub row: usize,
    pub col: usize,
    pub span: usize,
}

/// Columns of the grid. A character key spans 2, so a row of ten characters fills it.
pub const COLUMNS: usize = 20;

const LETTERS: [&str; 3] = ["qwertyuiop", "asdfghjklç", "zxcvbnm"];
/// The third row of letters starts one key in, as on a PC keyboard.
const LETTER_OFFSET: [usize; 3] = [0, 0, 1];
const SYMBOLS: [&str; 3] = ["1234567890", "@#$%&-+()/", ":;!?,._*\"'"];
/// Accents for pt-BR (and the ordinal and degree signs used in Portuguese text).
const ACCENTS: [&str; 2] = ["áàâãéêíóôõ", "úüçªº°´`^~"];

/// The keys of a page. `upper` applies to letters and accents; `password` adds the show key to the bottom row.
pub fn keys(layer: Layer, upper: bool, password: bool) -> Vec<Key> {
    let (rows, offsets): (Vec<&str>, Vec<usize>) = match layer {
        Layer::Letters => (LETTERS.to_vec(), LETTER_OFFSET.to_vec()),
        Layer::Symbols => (SYMBOLS.to_vec(), vec![0; SYMBOLS.len()]),
        Layer::Accents => (ACCENTS.to_vec(), vec![0; ACCENTS.len()]),
    };
    let mut keys = Vec::new();
    for (row, text) in rows.iter().enumerate() {
        for (n, c) in text.chars().enumerate() {
            let c = if upper && layer != Layer::Symbols { upper_char(c) } else { c };
            keys.push(Key { kind: KeyKind::Char(c), row, col: offsets[row] + 2 * n, span: 2 });
        }
    }
    let mut col = 0;
    for (kind, span) in bottom_row(layer, password) {
        keys.push(Key { kind, row: rows.len(), col, span });
        col += span;
    }
    keys
}

/// Page switches, then space (it takes what is left of the row), show (password only), delete, cancel and OK.
fn bottom_row(layer: Layer, password: bool) -> Vec<(KeyKind, usize)> {
    let mut row = match layer {
        Layer::Letters => vec![(KeyKind::ToSymbols, 2), (KeyKind::ToAccents, 2)],
        Layer::Symbols | Layer::Accents => vec![(KeyKind::ToLetters, 2)],
    };
    let mut tail = Vec::new();
    if password {
        tail.push((KeyKind::Show, 3));
    }
    tail.extend([(KeyKind::Delete, 3), (KeyKind::Cancel, 3), (KeyKind::Confirm, 2)]);
    let used: usize = row.iter().chain(tail.iter()).map(|(_, span)| span).sum();
    row.push((KeyKind::Space, COLUMNS - used));
    row.extend(tail);
    row
}

fn upper_char(c: char) -> char {
    c.to_uppercase().next().unwrap_or(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row_span(keys: &[Key], row: usize) -> usize {
        keys.iter().filter(|k| k.row == row).map(|k| k.span).sum()
    }

    #[test]
    fn every_page_fills_the_grid_on_its_bottom_row() {
        for layer in [Layer::Letters, Layer::Symbols, Layer::Accents] {
            for password in [false, true] {
                let keys = keys(layer, false, password);
                let bottom = keys.iter().map(|k| k.row).max().unwrap();
                assert_eq!(row_span(&keys, bottom), COLUMNS, "{layer:?} password={password}");
                assert!(keys.iter().all(|k| k.col + k.span <= COLUMNS), "{layer:?} fits the grid");
            }
        }
    }

    #[test]
    fn password_adds_the_show_key_only() {
        let plain = keys(Layer::Letters, false, false);
        let pw = keys(Layer::Letters, false, true);
        assert!(!plain.iter().any(|k| k.kind == KeyKind::Show));
        assert!(pw.iter().any(|k| k.kind == KeyKind::Show));
        assert_eq!(pw.len(), plain.len() + 1);
    }

    #[test]
    fn letters_have_pt_br_and_upper_case() {
        let lower = keys(Layer::Letters, false, false);
        assert!(lower.iter().any(|k| k.kind == KeyKind::Char('ç')));
        let upper = keys(Layer::Letters, true, false);
        assert!(upper.iter().any(|k| k.kind == KeyKind::Char('Ç')));
        assert!(!upper.iter().any(|k| k.kind == KeyKind::Char('a')));
    }

    #[test]
    fn symbols_hold_the_ip_characters() {
        let symbols = keys(Layer::Symbols, true, false);
        for c in ['1', '0', '.', ':', '-'] {
            assert!(symbols.iter().any(|k| k.kind == KeyKind::Char(c)), "symbols have {c}");
        }
    }
}
