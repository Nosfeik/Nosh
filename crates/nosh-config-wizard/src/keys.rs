//! From what a terminal sends to the keys the wizard knows.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Space,
    Enter,
    Escape,
    /// The one that deletes.
    Delete,
    /// Any other, of any alphabet: what one writes.
    Letter(char),
    /// Ctrl+C or Ctrl+D.
    Quit,
}

pub fn read(bytes: &[u8]) -> Vec<Key> {
    let mut keys = Vec::new();
    let mut rest = bytes;
    while let Some((first, after)) = rest.split_first() {
        rest = after;
        let key = match first {
            0x1b => match after.split_first() {
                Some((b'[' | b'O', tail)) => {
                    let end = tail.iter().position(|b| (0x40..=0x7e).contains(b));
                    let Some(end) = end else { return keys };
                    rest = &tail[end + 1..];
                    sequence(tail[end])
                }
                // A key with Alt.
                Some((_, tail)) if after.first() != Some(&0x1b) => {
                    rest = tail;
                    None
                }
                _ => Some(Key::Escape),
            },
            b' ' => Some(Key::Space),
            b'\r' | b'\n' => Some(Key::Enter),
            0x03 | 0x04 => Some(Key::Quit),
            0x08 | 0x7f => Some(Key::Delete),
            0..=0x1f => None,
            _ => {
                // The rest of the letter, if it takes more than a byte.
                let long = match first {
                    0xc0..=0xdf => 1,
                    0xe0..=0xef => 2,
                    0xf0..=0xf7 => 3,
                    _ => 0,
                };
                let whole = &bytes[bytes.len() - after.len() - 1..];
                let whole = whole.get(..=long).unwrap_or_default();
                let letter = std::str::from_utf8(whole).ok();
                rest = after.get(long..).unwrap_or_default();
                letter.and_then(|l| l.chars().next()).map(Key::Letter)
            }
        };
        keys.extend(key);
    }
    keys
}

fn sequence(end: u8) -> Option<Key> {
    Some(match end {
        b'A' => Key::Up,
        b'B' => Key::Down,
        b'C' => Key::Right,
        b'D' => Key::Left,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_terminal_sends() {
        for (bytes, keys) in [
            (&b"\x1b[A\x1bOB"[..], vec![Key::Up, Key::Down]),
            // With Shift or Ctrl they do the same.
            (b"\x1b[1;5C\x1b[D", vec![Key::Right, Key::Left]),
            (b" 2\r", vec![Key::Space, Key::Letter('2'), Key::Enter]),
            (b"\x1b", vec![Key::Escape]),
            (b"\x7fq", vec![Key::Delete, Key::Letter('q')]),
            (b"\x1b\x1b[A", vec![Key::Escape, Key::Up]),
            (b"\x1bx\x1b[200~\x1b[?62;4c\t", vec![]),
            (b"\x03", vec![Key::Quit]),
            (b"\x1b[1;", vec![]),
            (
                "ñ❯|".as_bytes(),
                vec![Key::Letter('ñ'), Key::Letter('❯'), Key::Letter('|')],
            ),
            (b"\xe2\x9d", vec![]),
            (b"\xffa", vec![Key::Letter('a')]),
        ] {
            assert_eq!(read(bytes), keys, "{bytes:?}");
        }
    }
}
