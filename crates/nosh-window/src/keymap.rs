//! The few keys this window knows, by their place, and what the others write:
//! that depends on the keyboard, and a whole library to know it would be too
//! much for a search of a word.

use crate::Key;
use std::collections::HashMap;

/// What each key writes, alone and with Shift.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Letters(HashMap<u32, [Option<char>; 2]>);

/// The key with a code of `evdev`.
pub fn key(code: u32, shift: bool, letters: &Letters) -> Option<Key> {
    // One that writes something is what it writes, wherever it is: a keyboard
    // that is a program numbers its keys as it wants.
    if let Some(c) = letters.of(code, shift) {
        return Some(Key::Letter(c));
    }
    Some(match code {
        1 => Key::Escape,
        14 => Key::Backspace,
        15 => Key::Tab,
        28 | 96 => Key::Enter,
        57 => Key::Space,
        103 => Key::Up,
        105 => Key::Left,
        106 => Key::Right,
        108 => Key::Down,
        111 => Key::Delete,
        _ => return None,
    })
}

/// Whether it says itself again while it is held. Only what moves or takes
/// letters out: Space would turn something on and off, and write it each time.
pub fn repeats(code: u32) -> bool {
    matches!(code, 14 | 15 | 103 | 105 | 106 | 108)
}

impl Letters {
    fn of(&self, code: u32, shift: bool) -> Option<char> {
        let [plain, up] = self.0.get(&code)?;
        if shift { up.or(*plain) } else { *plain }
    }

    /// From the pairs of a key and what it writes.
    pub fn new(all: impl IntoIterator<Item = (u32, [Option<char>; 2])>) -> Self {
        Self(all.into_iter().filter(|k| k.1[0].is_some()).collect())
    }

    /// Of an American keyboard, for when nobody says another.
    pub fn american() -> Self {
        let rows = [
            (2, "1234567890-="),
            (16, "qwertyuiop"),
            (30, "asdfghjkl"),
            (44, "zxcvbnm,./"),
        ];
        Self::new(rows.into_iter().flat_map(|(first, row)| {
            let both = |c: char| [Some(c), Some(c.to_ascii_uppercase())];
            (first..).zip(row.chars().map(both))
        }))
    }

    /// From the text of an XKB keymap.
    pub fn of_keymap(keymap: &str) -> Self {
        Self::read(keymap).unwrap_or_else(Self::american)
    }

    fn read(keymap: &str) -> Option<Self> {
        let (codes, symbols) = keymap.split_once("xkb_symbols")?;
        // `<AB01> = 52;`, which counts from eight.
        let codes: HashMap<&str, u32> = codes
            .split(';')
            .filter_map(|each| {
                let (name, number) = each.split_once('=')?;
                let name = name.rsplit_once('<')?.1.split_once('>')?.0;
                Some((name, number.trim().parse::<u32>().ok()?.checked_sub(8)?))
            })
            .collect();
        // `key <AB01> { [ z, Z ] };`, and with more in between if it has
        // several languages.
        let keys = symbols.split("key <").skip(1).filter_map(|key| {
            let (name, rest) = key.split_once('>')?;
            let rest = rest.split("};").next()?;
            // `symbols[Group1]= [ z, Z ]` has other brackets before.
            let list = rest.split('[').skip(1).find(|list| {
                let first = list.split([',', ']']).next().unwrap_or_default();
                letter(first.trim()).is_some()
            })?;
            let mut all = list.split(']').next()?.split(',').map(|n| letter(n.trim()));
            let both = [all.next().flatten(), all.next().flatten()];
            Some((*codes.get(name)?, both))
        });
        let all = Self::new(keys);
        (!all.0.is_empty()).then_some(all)
    }
}

/// What a name of XKB writes.
fn letter(name: &str) -> Option<char> {
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return Some(c);
    }
    // A keyboard that is a program says the number of each symbol.
    if let Some(code) = name.strip_prefix("0x") {
        return symbol(u32::from_str_radix(code, 16).ok()?);
    }
    if let Some(code) = name.strip_prefix('U').filter(|c| c.len() >= 4) {
        return char::from_u32(u32::from_str_radix(code, 16).ok()?);
    }
    const NAMES: &[(&str, char)] = &[
        ("period", '.'),
        ("comma", ','),
        ("minus", '-'),
        ("underscore", '_'),
        ("slash", '/'),
        ("colon", ':'),
        ("semicolon", ';'),
        ("at", '@'),
        ("numbersign", '#'),
        ("asterisk", '*'),
        ("plus", '+'),
        ("equal", '='),
        ("asciitilde", '~'),
        ("dollar", '$'),
        ("percent", '%'),
        ("ampersand", '&'),
        ("parenleft", '('),
        ("parenright", ')'),
        ("quotedbl", '"'),
        ("apostrophe", '\''),
        ("ntilde", 'ñ'),
        ("Ntilde", 'Ñ'),
    ];
    NAMES.iter().find(|n| n.0 == name).map(|n| n.1)
}

/// What a symbol of X11 writes.
pub fn symbol(symbol: u32) -> Option<char> {
    match symbol {
        0x20..=0x7e | 0xa0..=0xff => char::from_u32(symbol),
        0x0100_0000..=0x0110_ffff => char::from_u32(symbol - 0x0100_0000),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_keyboard_writes_its_own() {
        let keymap = |code: u32| {
            format!(
                "xkb_keymap {{\nxkb_keycodes \"x\" {{\n\tminimum = 8;\n\t<ESC> = 9;\n\t<AD01> = 24;\n\
                 \t<AC10> = 47;\n\t<AB01> = {code};\n}};\n\
                 xkb_symbols \"pc\" {{\n\tkey <AD01> {{ [ q, Q ] }};\n\tkey <AC10> {{ [ ntilde, Ntilde ] }};\n\
                 \tkey <ESC> {{ [ Escape ] }};\n\tkey <AB01> {{\n\t\t\
                 type= \"ALPHABETIC\",\n\t\tsymbols[Group1]= [ z, Z ]\n\t}};\n}};\n}};"
            )
        };
        let letters = Letters::of_keymap(&keymap(52));
        assert_eq!(key(44, false, &letters), Some(Key::Letter('z')));
        assert_eq!(key(16, true, &letters), Some(Key::Letter('Q')));
        assert_eq!(key(39, false, &letters), Some(Key::Letter('ñ')));
        assert_eq!(key(1, false, &letters), Some(Key::Escape));
        assert_eq!(key(17, false, &letters), None);
        let german = Letters::of_keymap(&keymap(29));
        assert_eq!(key(21, false, &german), Some(Key::Letter('z')));
        let program = Letters::of_keymap(
            "xkb_keycodes \"x\" {\n\t<K1> = 9;\n\t<K2> = 10;\n};\n\
             xkb_symbols \"x\" {\n\tkey <K1> {\t[ 0x64 ] };\n\tkey <K2> {\t[ 0x1002192 ] };\n};",
        );
        assert_eq!(key(1, false, &program), Some(Key::Letter('d')));
        assert_eq!(key(2, false, &program), Some(Key::Letter('→')));
        let none = Letters::of_keymap("");
        assert_eq!(key(44, false, &none), Some(Key::Letter('z')));
        assert_eq!(key(52, false, &none), Some(Key::Letter('.')));
        assert_eq!(symbol(0x7a), Some('z'));
        assert_eq!(symbol(0xff1b), None);
    }
}
