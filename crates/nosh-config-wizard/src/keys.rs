//! From what a terminal sends to the keys the wizard knows.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    /// Shift with an arrow: the piece goes with it.
    Raise,
    Lower,
    Space,
    Enter,
    /// Escape, or the key that deletes.
    Back,
    /// Any other: the numbers and letters of the answers, and those of what the
    /// bottom row says.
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
                    sequence(&tail[..end], tail[end])
                }
                // A key with Alt.
                Some((_, tail)) if after.first() != Some(&0x1b) => {
                    rest = tail;
                    None
                }
                _ => Some(Key::Back),
            },
            b' ' => Some(Key::Space),
            b'\r' | b'\n' => Some(Key::Enter),
            0x03 | 0x04 => Some(Key::Quit),
            0x08 | 0x7f => Some(Key::Back),
            // Where Shift and an arrow never arrive.
            b'K' => Some(Key::Raise),
            b'J' => Some(Key::Lower),
            letter @ 0x21..=0x7e => Some(Key::Letter(char::from(*letter))),
            _ => None,
        };
        keys.extend(key);
    }
    keys
}

fn sequence(numbers: &[u8], end: u8) -> Option<Key> {
    // `1;2A`: the second number, less one, says the modifiers.
    let mods = numbers
        .split(|b| *b == b';')
        .nth(1)
        .and_then(|n| std::str::from_utf8(n).ok()?.split(':').next()?.parse().ok())
        .map_or(0u8, |n: u8| n.saturating_sub(1));
    let shift = mods & 1 != 0;
    Some(match end {
        b'A' if shift => Key::Raise,
        b'B' if shift => Key::Lower,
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
            (b"\x1b[1;2A\x1b[1;2B", vec![Key::Raise, Key::Lower]),
            (b"\x1b[1;5C\x1b[D", vec![Key::Right, Key::Left]),
            (b" 2\r", vec![Key::Space, Key::Letter('2'), Key::Enter]),
            (b"\x1b", vec![Key::Back]),
            (b"\x7fq", vec![Key::Back, Key::Letter('q')]),
            (b"\x1b\x1b[A", vec![Key::Back, Key::Up]),
            (b"\x1bx\x1b[200~\x1b[?62;4c", vec![]),
            (b"\x03", vec![Key::Quit]),
            (b"\x1b[1;", vec![]),
        ] {
            assert_eq!(read(bytes), keys, "{bytes:?}");
        }
    }
}
