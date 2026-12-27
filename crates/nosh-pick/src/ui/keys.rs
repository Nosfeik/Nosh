//! What the terminal sends, taken apart: keys, the mouse, pastes, and its
//! answers to what it was asked.

use nosh_config::Mode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Char(char),
    Enter,
    AltEnter,
    Escape,
    Tab,
    BackTab,
    Backspace,
    Delete,
    Up,
    Down,
    Left,
    Right,
    WordLeft,
    WordRight,
    PageUp,
    PageDown,
    Home,
    End,
    /// With Ctrl, in small letters.
    Ctrl(char),
    Alt(char),
    Paste(String),
    /// Row and column from 1.
    Press(u16, u16),
    Release(u16, u16),
    WheelUp,
    WheelDown,
    /// Where the cursor is: the answer to `CSI 6n`.
    At(u16, u16),
    /// The theme of the terminal changed, or it says which one it has.
    Theme(Mode),
    /// Something that means nothing here.
    Nothing,
}

#[derive(Default)]
pub struct Decoder {
    pub bytes: Vec<u8>,
}

/// So long without its end and it is not a sequence.
const LONGEST: usize = 64;

impl Decoder {
    /// Whether what is left could be the start of something longer.
    pub fn waiting(&self) -> bool {
        !self.bytes.is_empty()
    }

    /// The next thing. `late`: nothing more is coming, so an Escape alone is
    /// the key.
    pub fn next(&mut self, late: bool) -> Option<Event> {
        let (event, size) = decode(&self.bytes, late)?;
        self.bytes.drain(..size.min(self.bytes.len()));
        Some(event)
    }
}

/// What was typed for whoever comes next: the answers of the terminal and the
/// mouse were for us.
pub fn typed(bytes: &[u8]) -> Vec<u8> {
    let mut kept = Vec::new();
    let mut at = 0;
    while let Some((event, size)) = decode(&bytes[at..], true) {
        let end = (at + size).min(bytes.len());
        let ours = matches!(
            event,
            Event::At(..)
                | Event::Theme(_)
                | Event::Press(..)
                | Event::Release(..)
                | Event::WheelUp
                | Event::WheelDown
                | Event::Nothing
        );
        if !ours {
            kept.extend_from_slice(&bytes[at..end]);
        }
        at = end;
    }
    kept
}

fn decode(bytes: &[u8], late: bool) -> Option<(Event, usize)> {
    let first = *bytes.first()?;
    let event = match first {
        0x1b => return escape(bytes, late),
        b'\r' => Event::Enter,
        b'\t' => Event::Tab,
        0x7f | 0x08 => Event::Backspace,
        0 => Event::Ctrl(' '),
        0x1c..=0x1f => Event::Ctrl(char::from(first + 0x40)),
        1..=0x1a => Event::Ctrl(char::from(first + 0x60)),
        _ => return letter(bytes, late),
    };
    Some((event, 1))
}

fn letter(bytes: &[u8], late: bool) -> Option<(Event, usize)> {
    let size = match bytes[0] {
        0..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf7 => 4,
        _ => return Some((Event::Nothing, 1)),
    };
    let Some(part) = bytes.get(..size) else {
        return late.then_some((Event::Nothing, bytes.len()));
    };
    match std::str::from_utf8(part)
        .ok()
        .and_then(|t| t.chars().next())
    {
        Some(c) => Some((Event::Char(c), size)),
        None => Some((Event::Nothing, 1)),
    }
}

fn escape(bytes: &[u8], late: bool) -> Option<(Event, usize)> {
    let alone = || late.then_some((Event::Escape, 1));
    let Some(second) = bytes.get(1) else {
        return alone();
    };
    match second {
        b'[' => match csi(bytes) {
            Some(found) => Some(found),
            None if bytes.len() > LONGEST && !bytes.starts_with(PASTE) => {
                Some((Event::Nothing, bytes.len()))
            }
            None if late && bytes.len() == 2 => Some((Event::Alt('['), 2)),
            None if late && !bytes.starts_with(PASTE) => Some((Event::Nothing, bytes.len())),
            None => None,
        },
        b'O' => match bytes.get(2) {
            Some(key) => Some((arrow(*key, 1), 3)),
            None => late.then_some((Event::Alt('O'), 2)),
        },
        b']' => {
            // OSC: up to BEL or ESC \.
            let end = bytes.iter().position(|b| *b == 7).map(|at| (at, at + 1));
            let long = bytes
                .windows(2)
                .skip(2)
                .position(|w| w == b"\x1b\\")
                .map(|at| (at + 2, at + 4));
            match end.or(long) {
                Some((text, size)) => Some((background(&bytes[2..text]), size)),
                None if late || bytes.len() > LONGEST => Some((Event::Nothing, bytes.len())),
                None => None,
            }
        }
        b'\r' | b'\n' => Some((Event::AltEnter, 2)),
        // Escape twice, or before another key.
        0x1b => Some((Event::Escape, 1)),
        0x7f | 0x08 => Some((Event::Ctrl('w'), 2)),
        _ => letter(&bytes[1..], late).map(|(event, size)| match event {
            Event::Char(c) => (Event::Alt(c), size + 1),
            _ => (Event::Nothing, size + 1),
        }),
    }
}

fn background(text: &[u8]) -> Event {
    std::str::from_utf8(text)
        .ok()
        .and_then(|t| t.strip_prefix("11;"))
        .and_then(Mode::of_background)
        .map_or(Event::Nothing, Event::Theme)
}

const PASTE: &[u8] = b"\x1b[200~";

fn csi(bytes: &[u8]) -> Option<(Event, usize)> {
    let end = 2 + bytes[2..].iter().position(|b| (0x40..=0x7e).contains(b))?;
    let size = end + 1;
    let text = std::str::from_utf8(&bytes[2..end]).unwrap_or("");
    if text == "200" && bytes[end] == b'~' {
        let stop = memchr::memmem::find(&bytes[size..], b"\x1b[201~")?;
        let pasted = String::from_utf8_lossy(&bytes[size..size + stop]);
        return Some((Event::Paste(pasted.into_owned()), size + stop + 6));
    }
    let mark = text.chars().next().filter(|c| "<?".contains(*c));
    let mut numbers = text.trim_start_matches(['<', '?']).split(';').map(|n| {
        n.split(':')
            .next()
            .and_then(|n| n.parse::<u16>().ok())
            .unwrap_or(0)
    });
    let (one, two, three) = (
        numbers.next().unwrap_or(0),
        numbers.next().unwrap_or(0),
        numbers.next().unwrap_or(0),
    );
    let event = match (mark, bytes[end]) {
        (Some('<'), b'M') => match one {
            0 => Event::Press(three, two),
            64 => Event::WheelUp,
            65 => Event::WheelDown,
            _ => Event::Nothing,
        },
        (Some('<'), b'm') if one == 0 => Event::Release(three, two),
        (Some('?'), b'n') if one == 997 => match two {
            2 => Event::Theme(Mode::Light),
            _ => Event::Theme(Mode::Dark),
        },
        (Some(_), _) => Event::Nothing,
        (None, b'R') => Event::At(one, two),
        (None, b'Z') => Event::BackTab,
        // Keys said with a number (CSI u).
        (None, b'u') => match (one, two) {
            (13, 0 | 1) => Event::Enter,
            (13, 3) => Event::AltEnter,
            (27, _) => Event::Escape,
            (9, 2) => Event::BackTab,
            _ => Event::Nothing,
        },
        (None, b'~') => match one {
            1 | 7 => Event::Home,
            4 | 8 => Event::End,
            3 => Event::Delete,
            5 => Event::PageUp,
            6 => Event::PageDown,
            _ => Event::Nothing,
        },
        (None, key) => arrow(key, two),
    };
    Some((event, size))
}

/// `with`: 3 is Alt, 5 is Ctrl.
fn arrow(key: u8, with: u16) -> Event {
    let word = matches!(with, 3 | 5);
    match key {
        b'A' => Event::Up,
        b'B' => Event::Down,
        b'C' if word => Event::WordRight,
        b'D' if word => Event::WordLeft,
        b'C' => Event::Right,
        b'D' => Event::Left,
        b'H' => Event::Home,
        b'F' => Event::End,
        b'M' => Event::Enter,
        _ => Event::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(bytes: &[u8]) -> Vec<Event> {
        let mut decoder = Decoder {
            bytes: bytes.to_vec(),
        };
        let mut events = Vec::new();
        while let Some(event) = decoder.next(true) {
            events.push(event);
        }
        assert!(!decoder.waiting());
        events
    }

    #[test]
    fn keys_and_answers_are_told_apart() {
        for (bytes, want) in [
            (&b"a\xc3\xb1"[..], &[Event::Char('a'), Event::Char('ñ')][..]),
            (b"\r\t\x7f", &[Event::Enter, Event::Tab, Event::Backspace]),
            (
                b"\x0e\x10\x0a\x0b",
                &[
                    Event::Ctrl('n'),
                    Event::Ctrl('p'),
                    Event::Ctrl('j'),
                    Event::Ctrl('k'),
                ],
            ),
            (b"\x03\x1f", &[Event::Ctrl('c'), Event::Ctrl('_')]),
            (b"\x1b", &[Event::Escape]),
            (b"\x1b\r", &[Event::AltEnter]),
            (
                b"\x1b[A\x1bOB\x1b[1;5C\x1b[Z",
                &[Event::Up, Event::Down, Event::WordRight, Event::BackTab],
            ),
            (
                b"\x1b[5~\x1b[3~\x1b[H",
                &[Event::PageUp, Event::Delete, Event::Home],
            ),
            (b"\x1bd\x1b\x7f", &[Event::Alt('d'), Event::Ctrl('w')]),
            (
                b"\x1b[<0;12;34M\x1b[<0;12;34m\x1b[<64;1;1M",
                &[Event::Press(34, 12), Event::Release(34, 12), Event::WheelUp],
            ),
            (b"\x1b[24;80R", &[Event::At(24, 80)]),
            (
                b"\x1b[200~a\rb\x1b[201~c",
                &[Event::Paste("a\rb".into()), Event::Char('c')],
            ),
            (
                b"\x1b]11;rgb:fafa/fafa/fbfb\x1b\\x",
                &[Event::Theme(Mode::Light), Event::Char('x')],
            ),
            (
                b"\x1b]11;rgb:1616/1818/1d1d\x07",
                &[Event::Theme(Mode::Dark)],
            ),
            (b"\x1b[?997;2n", &[Event::Theme(Mode::Light)]),
            (b"\xff\xc3", &[Event::Nothing, Event::Nothing]),
        ] {
            assert_eq!(all(bytes), want, "{:?}", String::from_utf8_lossy(bytes));
        }
    }

    #[test]
    fn what_is_typed_ahead_is_not_lost() {
        let bytes = b"a.b\x1b[24;80R\x1b[A\x1b[<0;1;2m\x1b[200~x y\x1b[201~\r";
        assert_eq!(typed(bytes), b"a.b\x1b[A\x1b[200~x y\x1b[201~\r");
        assert_eq!(typed(b""), b"");
    }

    #[test]
    fn half_a_sequence_waits_for_the_rest() {
        for whole in [
            &b"\x1b[<0;12;34M"[..],
            b"\x1b[200~x\x1b[201~",
            b"\xe6\x97\xa5",
            b"\x1b]11;rgb:0/0/0\x07",
        ] {
            for cut in 1..whole.len() {
                let mut decoder = Decoder {
                    bytes: whole[..cut].to_vec(),
                };
                assert_eq!(decoder.next(false), None, "{:?}", &whole[..cut]);
                decoder.bytes.extend_from_slice(&whole[cut..]);
                assert!(decoder.next(false).is_some());
                assert!(!decoder.waiting());
            }
        }
    }
}
