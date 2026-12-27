//! The framing: one header line in ASCII, then the fields' bytes.
//!
//! ```text
//! <kind> <id> <len1> <len2> ...\n<field1><field2>...
//! ```
//!
//! zsh writes and reads this with `syswrite`, `sysread` and arithmetic, and
//! nothing inside a field has to be escaped.

/// Longest header line accepted.
pub const MAX_HEADER: usize = 4096;
/// Most fields in one frame.
pub const MAX_FIELDS: usize = 512;
/// Largest body accepted, all fields together.
pub const MAX_BODY: usize = 4 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub kind: String,
    pub id: u64,
    pub fields: Vec<Vec<u8>>,
}

impl Frame {
    pub fn new(kind: &str, id: u64, fields: Vec<Vec<u8>>) -> Self {
        Self {
            kind: kind.to_owned(),
            id,
            fields,
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        encode(&self.kind, self.id, &self.fields)
    }

    /// A field as text; bytes that are not UTF-8 become replacement marks.
    pub fn text(&self, field: usize) -> String {
        self.fields
            .get(field)
            .map(|f| String::from_utf8_lossy(f).into_owned())
            .unwrap_or_default()
    }
}

pub fn encode<F: AsRef<[u8]>>(kind: &str, id: u64, fields: &[F]) -> Vec<u8> {
    let body: usize = fields.iter().map(|f| f.as_ref().len()).sum();
    let mut out = Vec::with_capacity(32 + fields.len() * 6 + body);
    out.extend_from_slice(kind.as_bytes());
    out.extend_from_slice(format!(" {id}").as_bytes());
    for field in fields {
        out.extend_from_slice(format!(" {}", field.as_ref().len()).as_bytes());
    }
    out.push(b'\n');
    for field in fields {
        out.extend_from_slice(field.as_ref());
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameError {
    /// The header is not a header; there is no way to find the next frame.
    Malformed,
    TooLarge,
}

impl std::fmt::Display for FrameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Malformed => "malformed frame",
            Self::TooLarge => "frame too large",
        })
    }
}

impl std::error::Error for FrameError {}

/// Collects bytes as they come and gives whole frames.
#[derive(Debug, Default)]
pub struct Decoder {
    buffer: Vec<u8>,
}

impl Decoder {
    pub fn push(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
    }

    /// The next whole frame, `None` while it is still incomplete. After an
    /// error the stream cannot be followed any more: close it.
    pub fn next_frame(&mut self) -> Result<Option<Frame>, FrameError> {
        let Some(newline) = self.buffer.iter().position(|b| *b == b'\n') else {
            if self.buffer.len() > MAX_HEADER {
                return Err(FrameError::TooLarge);
            }
            return Ok(None);
        };
        if newline > MAX_HEADER {
            return Err(FrameError::TooLarge);
        }
        let header =
            std::str::from_utf8(&self.buffer[..newline]).map_err(|_| FrameError::Malformed)?;
        let mut parts = header.split(' ');
        let kind = parts.next().filter(|k| valid_kind(k));
        let id = parts.next().and_then(|id| id.parse::<u64>().ok());
        let (Some(kind), Some(id)) = (kind, id) else {
            return Err(FrameError::Malformed);
        };
        let mut lengths = Vec::new();
        let mut body = 0usize;
        for part in parts {
            let length: usize = part.parse().map_err(|_| FrameError::Malformed)?;
            body = body.checked_add(length).ok_or(FrameError::TooLarge)?;
            lengths.push(length);
            if lengths.len() > MAX_FIELDS || body > MAX_BODY {
                return Err(FrameError::TooLarge);
            }
        }
        let start = newline + 1;
        if self.buffer.len() < start + body {
            return Ok(None);
        }
        let kind = kind.to_owned();
        let mut at = start;
        let mut fields = Vec::with_capacity(lengths.len());
        for length in lengths {
            fields.push(self.buffer[at..at + length].to_vec());
            at += length;
        }
        self.buffer.drain(..at);
        Ok(Some(Frame { kind, id, fields }))
    }
}

fn valid_kind(kind: &str) -> bool {
    (1..=32).contains(&kind.len())
        && kind
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(kind: &str, id: u64, fields: &[&str]) -> Frame {
        Frame::new(
            kind,
            id,
            fields.iter().map(|f| f.as_bytes().to_vec()).collect(),
        )
    }

    #[test]
    fn a_frame_survives_the_trip() {
        let sent = frame("highlight", 7, &["12", "echo 'a\nb' ñ", ""]);
        let mut decoder = Decoder::default();
        decoder.push(&sent.encode());
        assert_eq!(decoder.next_frame(), Ok(Some(sent)));
        assert_eq!(decoder.next_frame(), Ok(None));
    }

    #[test]
    fn the_header_is_plain_text() {
        assert_eq!(
            frame("highlight", 3, &["ab", "c"]).encode(),
            b"highlight 3 2 1\nabc"
        );
    }

    #[test]
    fn frames_arrive_in_any_pieces() {
        let first = frame("a", 1, &["one", "two"]);
        let second = frame("b", 2, &[]);
        let mut bytes = first.encode();
        bytes.extend(second.encode());
        let mut decoder = Decoder::default();
        let mut got = Vec::new();
        for byte in bytes {
            decoder.push(&[byte]);
            while let Some(frame) = decoder.next_frame().unwrap() {
                got.push(frame);
            }
        }
        assert_eq!(got, vec![first, second]);
    }

    #[test]
    fn garbage_and_giants_are_refused() {
        for bad in [
            "\n",
            "x\n",
            "x y\n",
            "UP 1\n",
            "x 1 -3\n",
            "x 1 99999999999999999999\n",
        ] {
            let mut decoder = Decoder::default();
            decoder.push(bad.as_bytes());
            assert!(decoder.next_frame().is_err(), "{bad:?}");
        }
        let mut decoder = Decoder::default();
        decoder.push(b"x 1 999999999\n");
        assert_eq!(decoder.next_frame(), Err(FrameError::TooLarge));
        let mut decoder = Decoder::default();
        decoder.push(&vec![b'a'; MAX_HEADER + 1]);
        assert_eq!(decoder.next_frame(), Err(FrameError::TooLarge));
    }
}
