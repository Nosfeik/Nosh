//! The few keys this window knows, by their place: only which one writes a z
//! depends on the keyboard, and a whole library to know it would be too much.

use crate::Key;

/// The key with a code of `evdev`.
pub fn key(code: u32, undo: u32) -> Option<Key> {
    Some(match code {
        1 => Key::Escape,
        15 => Key::Tab,
        28 | 96 => Key::Enter,
        57 => Key::Space,
        103 => Key::Up,
        105 => Key::Left,
        106 => Key::Right,
        108 => Key::Down,
        code if code == undo => Key::Undo,
        _ => return None,
    })
}

/// Whether it says itself again while it is held. Only what moves: Space
/// would turn something on and off, and write it each time.
pub fn repeats(code: u32) -> bool {
    matches!(code, 15 | 103 | 105 | 106 | 108)
}

/// The code of the key in `evdev` numbers, from the text of an XKB keymap;
/// that of an American keyboard when it does not say.
pub fn undo_key(keymap: &str) -> u32 {
    find(keymap).unwrap_or(QWERTY)
}

pub const QWERTY: u32 = 44;

fn find(keymap: &str) -> Option<u32> {
    let (codes, symbols) = keymap.split_once("xkb_symbols")?;
    // `key <AB01> { [ z, Z ] };`, and with more in between if it has several
    // languages.
    let name = symbols.split("key <").skip(1).find_map(|key| {
        let (name, rest) = key.split_once('>')?;
        let rest = rest.split("};").next()?;
        // `symbols[Group1]= [ z, Z ]` has other brackets before.
        rest.split('[').skip(1).find_map(|list| {
            let first = list.split([',', ']']).next()?.trim();
            (first == "z").then(|| name.to_owned())
        })
    })?;
    let rest = codes.split(&format!("<{name}>")).nth(1)?;
    let number = rest.trim_start().strip_prefix('=')?.split(';').next()?;
    // XKB counts from eight.
    number.trim().parse::<u32>().ok()?.checked_sub(8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_z_of_each_keyboard() {
        let keymap = |code: u32| {
            format!(
                "xkb_keymap {{\nxkb_keycodes \"x\" {{\n\t<ESC> = 9;\n\t<AB01> = {code};\n}};\n\
                 xkb_symbols \"pc\" {{\n\tkey <AD01> {{ [ q, Q ] }};\n\tkey <AB01> {{\n\t\t\
                 type= \"ALPHABETIC\",\n\t\tsymbols[Group1]= [ z, Z ]\n\t}};\n}};\n}};"
            )
        };
        assert_eq!(undo_key(&keymap(52)), 44);
        assert_eq!(undo_key(&keymap(29)), 21);
        assert_eq!(undo_key(&keymap(52).replace("[ z,", "[ y,")), QWERTY);
        assert_eq!(undo_key(""), QWERTY);
    }
}
