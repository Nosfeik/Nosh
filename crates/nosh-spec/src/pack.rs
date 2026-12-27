//! Reads what `build.rs` packed. The data is inside the binary, and the
//! kernel brings to memory only the pages that are read: a tool nobody types
//! costs nothing.

use crate::Text;

static DATA: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/specs.bin"));

/// The parts of the file, in the order they are written.
#[derive(Clone, Copy)]
pub(crate) enum Part {
    Kinds,
    Syntaxes,
    Places,
    Names,
    Tools,
    Templates,
    Tables,
    Values,
    Wordlists,
}

/// A place in the data. What is not there reads as zero, as empty.
pub(crate) struct Unpack {
    at: usize,
}

impl Unpack {
    pub fn part(part: Part) -> Self {
        let at = part as usize * 4;
        let start = DATA.get(at..at + 4).and_then(|b| b.try_into().ok());
        Self::at(start.map_or(usize::MAX, |b| u32::from_le_bytes(b) as usize))
    }

    pub fn at(at: usize) -> Self {
        Self { at }
    }

    pub fn number(&mut self) -> usize {
        let mut n = 0;
        for shift in (0..usize::BITS).step_by(7) {
            let byte = DATA.get(self.at).copied().unwrap_or(0);
            self.at = self.at.saturating_add(1);
            n |= usize::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                break;
            }
        }
        n
    }

    pub fn text(&mut self) -> &'static str {
        let head = self.number();
        let size = head >> 1;
        let from = if head & 1 == 1 {
            self.number()
        } else {
            let here = self.at;
            self.at = here.saturating_add(size);
            here
        };
        DATA.get(from..from.saturating_add(size))
            .and_then(|b| std::str::from_utf8(b).ok())
            .unwrap_or_default()
    }

    pub fn both(&mut self) -> Text {
        Text {
            en: self.text(),
            es: self.text(),
        }
    }

    pub fn list<T>(&mut self, mut each: impl FnMut(&mut Self) -> T) -> Vec<T> {
        let count = self.number().min(DATA.len());
        (0..count).map(|_| each(self)).collect()
    }

    pub fn strings(&mut self) -> Vec<&'static str> {
        self.list(Self::text)
    }
}

/// Bytes the specs take in the binary.
pub fn size() -> usize {
    DATA.len()
}
