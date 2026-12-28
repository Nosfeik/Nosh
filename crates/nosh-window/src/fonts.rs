//! The letters: finds the files, and draws glyphs once each.
//!
//! The interface is in Roboto Condensed, and the preview in the font of the
//! person's terminal, as far as kitty says it. No fontconfig: the names of
//! the files are enough nearly always, and the names inside them the rest.

use memmap2::Mmap;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use swash::scale::{Render, ScaleContext, Source};
use swash::shape::ShapeContext;
use swash::zeno::{Format, Vector};
use swash::{FontRef, StringId};

/// The coverage of a glyph, and where it goes from the pen.
#[derive(Debug)]
pub struct Mask {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// Which letters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Voice {
    /// The interface.
    Plain,
    Bold,
    /// The terminal.
    Mono,
    MonoBold,
}

struct Face {
    font: FontRef<'static>,
    /// A variable font that has to be told its weight.
    weight: Option<f32>,
}

type Key = (Voice, usize, u16, u32, u8);

pub struct Fonts {
    faces: HashMap<Voice, Vec<Face>>,
    scale: ScaleContext,
    shape: ShapeContext,
    made: HashMap<Key, Option<Rc<Mask>>>,
    /// The texts of the last frames, which are nearly always the same.
    shaped: HashMap<(Voice, u32), HashMap<String, Rc<Shaped>>>,
    /// The drawings of the terminal, in the box they were asked for.
    fitted: HashMap<(char, u32, i32, i32), Option<Rc<Mask>>>,
}

/// The glyphs of a text and where each one goes, and how wide it all is.
pub type Shaped = (Vec<(u16, f32)>, f32);

/// How many texts are remembered: what one writes would never end.
const TEXTS: usize = 600;

/// Cells of the terminal, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cell {
    pub size: f32,
    pub width: i32,
    pub height: i32,
    pub base: i32,
}

const UI: &[&str] = &[
    "Roboto Condensed",
    "Roboto",
    "Noto Sans",
    "DejaVu Sans",
    "Cantarell",
    "Liberation Sans",
];
const MONO: &[&str] = &[
    "JetBrainsMono Nerd Font",
    "Mononoki Nerd Font",
    "Symbols Nerd Font Mono",
    "JetBrains Mono",
    "DejaVu Sans Mono",
    "Liberation Mono",
    "Noto Sans Mono",
];

impl Fonts {
    /// `None` where there is not a single font to write with.
    pub fn new() -> Option<Self> {
        let files = Files::find();
        let mut mono: Vec<String> = kitty_family().into_iter().collect();
        mono.extend(MONO.iter().map(|m| (*m).to_owned()));
        let ui: Vec<String> = UI.iter().map(|m| (*m).to_owned()).collect();
        let mut faces = HashMap::new();
        for (voice, names, bold) in [
            (Voice::Plain, &ui, false),
            (Voice::Bold, &ui, true),
            (Voice::Mono, &mono, false),
            (Voice::MonoBold, &mono, true),
        ] {
            // A second one, for the drawings the first may not have.
            let most = if matches!(voice, Voice::Plain | Voice::Bold) {
                1
            } else {
                3
            };
            let found: Vec<Face> = names
                .iter()
                .filter_map(|name| files.face(name, bold))
                .take(most)
                .collect();
            faces.insert(voice, found);
        }
        // Better the letters of the terminal than none.
        for (voice, other) in [
            (Voice::Plain, Voice::Mono),
            (Voice::Bold, Voice::MonoBold),
            (Voice::Mono, Voice::Plain),
            (Voice::MonoBold, Voice::Bold),
        ] {
            if faces.get(&voice).is_none_or(Vec::is_empty) {
                let borrowed: Vec<Face> = faces
                    .get(&other)?
                    .iter()
                    .map(|f| Face {
                        font: f.font,
                        weight: f.weight,
                    })
                    .collect();
                if borrowed.is_empty() {
                    return None;
                }
                faces.insert(voice, borrowed);
            }
        }
        Some(Self {
            faces,
            scale: ScaleContext::new(),
            shape: ShapeContext::new(),
            made: HashMap::new(),
            shaped: HashMap::new(),
            fitted: HashMap::new(),
        })
    }

    /// Forgets the glyphs already drawn: the scale is another.
    pub fn clear(&mut self) {
        self.made.clear();
        self.shaped.clear();
        self.fitted.clear();
    }

    /// Ascent and descent, in pixels.
    fn line(&self, voice: Voice, px: f32) -> (f32, f32) {
        self.faces[&voice].first().map_or((px, 0.0), |face| {
            let metrics = face.font.metrics(&[]).scale(px);
            (metrics.ascent, metrics.descent)
        })
    }

    /// From the base of the letters to the middle of a capital.
    pub fn middle(&self, voice: Voice, px: f32) -> f32 {
        let metrics = self.faces[&voice].first().map(|f| f.font.metrics(&[]));
        let tall = metrics.map_or(0.0, |m| m.scale(px).cap_height);
        if tall > 0.0 { tall / 2.0 } else { px * 0.35 }
    }

    pub fn shape(&mut self, voice: Voice, px: f32, text: &str) -> Rc<Shaped> {
        let size = (px * 64.0) as u32;
        let known = self.shaped.entry((voice, size)).or_default();
        if let Some(shaped) = known.get(text) {
            return shaped.clone();
        }
        let shaped = Rc::new(self.shape_new(voice, px, text));
        let known = self.shaped.entry((voice, size)).or_default();
        if known.len() > TEXTS {
            known.clear();
        }
        known.insert(text.to_owned(), shaped.clone());
        shaped
    }

    fn shape_new(&mut self, voice: Voice, px: f32, text: &str) -> Shaped {
        let Some(face) = self.faces[&voice].first() else {
            return (Vec::new(), 0.0);
        };
        let builder = self.shape.builder(face.font).size(px);
        let mut shaper = match face.weight {
            Some(weight) => builder.variations(&[("wght", weight)]).build(),
            None => builder.build(),
        };
        shaper.add_str(text);
        let (mut glyphs, mut at) = (Vec::new(), 0.0);
        shaper.shape_with(|cluster| {
            for glyph in cluster.glyphs {
                glyphs.push((glyph.id, at + glyph.x));
                at += glyph.advance;
            }
        });
        (glyphs, at)
    }

    /// A glyph of the first font of a voice, `shift` quarters of a pixel to
    /// the right.
    pub fn glyph(&mut self, voice: Voice, id: u16, px: f32, shift: u8) -> Option<Rc<Mask>> {
        self.draw(voice, 0, id, px, shift)
    }

    fn draw(&mut self, voice: Voice, face: usize, id: u16, px: f32, shift: u8) -> Option<Rc<Mask>> {
        let key = (voice, face, id, (px * 64.0) as u32, shift);
        if let Some(mask) = self.made.get(&key) {
            return mask.clone();
        }
        let from = self.faces[&voice].get(face)?;
        let builder = self.scale.builder(from.font).size(px).hint(false);
        let mut scaler = match from.weight {
            Some(weight) => builder.variations(&[("wght", weight)]).build(),
            None => builder.build(),
        };
        let image = Render::new(&[Source::Outline])
            .format(Format::Alpha)
            .offset(Vector::new(f32::from(shift) / 4.0, 0.0))
            .render(&mut scaler, id);
        let mask = image.filter(|i| i.placement.width > 0).map(|image| {
            Rc::new(Mask {
                left: image.placement.left,
                top: image.placement.top,
                width: image.placement.width,
                height: image.placement.height,
                data: image.data,
            })
        });
        self.made.insert(key, mask.clone());
        mask
    }

    /// The cell of the terminal: letters of `px` pixels, or less if a row of
    /// `columns` would not fit in `room`.
    pub fn cell(&self, px: f32, room: i32, columns: i32) -> Cell {
        let advance = self.faces[&Voice::Mono].first().map_or(0.6, |face| {
            let id = face.font.charmap().map('0');
            face.font.glyph_metrics(&[]).scale(1.0).advance_width(id)
        });
        let most = room / columns.max(1);
        let natural = (advance * px).round().max(1.0) as i32;
        let (size, width) = if natural > most && most > 0 {
            (px * most as f32 / natural as f32, most)
        } else {
            (px, natural)
        };
        let (ascent, descent) = self.line(Voice::Mono, size);
        // What a terminal does: whole pixels, and a tenth of air.
        let (ascent, descent) = (ascent.ceil() as i32, descent.ceil() as i32);
        let tall = ascent + descent;
        let height = (tall as f32 * 1.10).round() as i32;
        Cell {
            size,
            width,
            height,
            base: ((height - tall) as f32 / 2.0).round() as i32 + ascent,
        }
    }

    /// A character of the terminal, from the first font that has it.
    pub fn letter(&mut self, bold: bool, c: char, cell: &Cell) -> Option<Rc<Mask>> {
        let voice = if bold { Voice::MonoBold } else { Voice::Mono };
        let (face, id) = self.faces[&voice]
            .iter()
            .enumerate()
            .find_map(|(at, face)| Some((at, face.font.charmap().map(c))).filter(|f| f.1 != 0))?;
        self.draw(voice, face, id, cell.size, 0)
    }

    /// One of the drawings of a Nerd Font, to fit in a box and in its middle,
    /// as a terminal puts it. What comes back is placed from the corner of
    /// the box.
    pub fn picture(&mut self, c: char, size: f32, width: i32, height: i32) -> Option<Rc<Mask>> {
        let key = (c, (size * 64.0) as u32, width, height);
        if let Some(mask) = self.fitted.get(&key) {
            return mask.clone();
        }
        let mask = match filling(c, width, height) {
            Some(mask) => Some(Rc::new(mask)),
            None => self.fit(c, size, width, height),
        };
        self.fitted.insert(key, mask.clone());
        mask
    }

    fn fit(&mut self, c: char, size: f32, width: i32, height: i32) -> Option<Rc<Mask>> {
        let (at, id) = self.faces[&Voice::Mono]
            .iter()
            .enumerate()
            .find_map(|(at, face)| Some((at, face.font.charmap().map(c))).filter(|f| f.1 != 0))?;
        const BIG: f32 = 200.0;
        let face = &self.faces[&Voice::Mono][at];
        let mut scaler = self.scale.builder(face.font).size(BIG).hint(false).build();
        let bounds = scaler.scale_outline(id)?.bounds();
        let (wide, tall) = (bounds.width().max(1.0), bounds.height().max(1.0));
        let px = size
            .min(BIG * width as f32 / wide)
            .min(BIG * height as f32 / tall);
        let mask = self.draw(Voice::Mono, at, id, px, 0)?;
        Some(Rc::new(Mask {
            left: (width - mask.width as i32) / 2,
            top: (height - mask.height as i32) / 2,
            width: mask.width,
            height: mask.height,
            data: mask.data.clone(),
        }))
    }

    pub fn has_picture(&self, c: char) -> bool {
        self.faces[&Voice::Mono]
            .iter()
            .any(|face| face.font.charmap().map(c) != 0)
    }
}

/// The ends of a background, which terminals draw themselves: they fill the
/// cell from side to side, and a font leaves a line between them.
fn filling(c: char, width: i32, height: i32) -> Option<Mask> {
    let inside: fn(f32, f32) -> bool = match c {
        '\u{e0b0}' => |x, y| x <= 1.0 - (2.0 * y - 1.0).abs(),
        '\u{e0b2}' => |x, y| 1.0 - x <= 1.0 - (2.0 * y - 1.0).abs(),
        '\u{e0b4}' => |x, y| x.hypot(2.0 * y - 1.0) <= 1.0,
        '\u{e0b6}' => |x, y| (1.0 - x).hypot(2.0 * y - 1.0) <= 1.0,
        '\u{e0bc}' => |x, y| x + y <= 1.0,
        '\u{e0ba}' => |x, y| x + y >= 1.0,
        _ => return None,
    };
    let data = (0..height)
        .flat_map(|row| (0..width).map(move |column| (row, column)))
        .map(|(row, column)| {
            // Sixteen looks at each pixel.
            let there = (0..16)
                .filter(|n| {
                    let dx = (column as f32 + ((n % 4) as f32 + 0.5) / 4.0) / width as f32;
                    let dy = (row as f32 + ((n / 4) as f32 + 0.5) / 4.0) / height as f32;
                    inside(dx, dy)
                })
                .count();
            (there * 255 / 16) as u8
        })
        .collect();
    Some(Mask {
        left: 0,
        top: 0,
        width: width as u32,
        height: height as u32,
        data,
    })
}

/// Whether a drawing fills its cell and no more, whatever comes after it.
pub fn fills(c: char) -> bool {
    matches!(c, '\u{e0b0}'..='\u{e0bf}')
}

/// The font files of the system.
struct Files(Vec<PathBuf>);

impl Files {
    fn find() -> Self {
        let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
        let home = var("HOME").map(PathBuf::from);
        let mut dirs: Vec<PathBuf> = Vec::new();
        match (var("XDG_DATA_HOME"), &home) {
            (Some(data), _) => dirs.push(PathBuf::from(data).join("fonts")),
            (None, Some(home)) => dirs.push(home.join(".local/share/fonts")),
            _ => {}
        }
        dirs.extend(home.map(|h| h.join(".fonts")));
        let system = var("XDG_DATA_DIRS").map_or_else(
            || vec![PathBuf::from("/usr/local/share"), "/usr/share".into()],
            |all| std::env::split_paths(&all).collect(),
        );
        dirs.extend(system.iter().map(|d| d.join("fonts")));
        dirs.push("/usr/share/fonts".into());
        dirs.dedup();
        let mut files = Vec::new();
        for dir in &dirs {
            walk(dir, &mut files, 6);
        }
        Self(files)
    }

    fn face(&self, family: &str, bold: bool) -> Option<Face> {
        let want = plain(family);
        let styles: &[&str] = if bold {
            &["bold", "semibold", "regular", ""]
        } else {
            &["regular", "", "medium", "book"]
        };
        let named = |style: &str| {
            self.0.iter().find(|file| {
                let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                // `Roboto[wght].ttf`: every weight in one file.
                let stem = stem.split('[').next().unwrap_or(stem);
                let (name, own) = stem.split_once('-').unwrap_or((stem, ""));
                plain(name) == want && plain(own) == style
            })
        };
        let file = match styles.iter().find_map(|s| named(s)) {
            Some(file) => file.clone(),
            None => self.by_its_name(family, bold)?,
        };
        load(&file, bold)
    }

    /// Asks each file for its family. Slow, and only for a font whose file is
    /// not called as it is.
    fn by_its_name(&self, family: &str, bold: bool) -> Option<PathBuf> {
        let first = plain(family.split(' ').next()?);
        let mut second = None;
        for file in &self.0 {
            let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            if !plain(stem).contains(first.get(..4).unwrap_or(&first)) {
                continue;
            }
            let Some(font) = map(file) else { continue };
            let text = |id| {
                let found = font.localized_strings().find_by_id(id, None);
                found.map(|s| s.to_string()).unwrap_or_default()
            };
            let family_of = [text(StringId::TypographicFamily), text(StringId::Family)];
            if !family_of.iter().any(|f| plain(f) == plain(family)) {
                continue;
            }
            let style = plain(&text(StringId::SubFamily));
            if style == if bold { "bold" } else { "regular" } {
                return Some(file.clone());
            }
            second.get_or_insert_with(|| file.clone());
        }
        second
    }
}

fn plain(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase()
}

fn walk(dir: &Path, files: &mut Vec<PathBuf>, deep: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let known = path.extension().and_then(|e| e.to_str());
        if matches!(known, Some("ttf" | "otf" | "ttc" | "TTF" | "OTF")) {
            files.push(path);
        } else if deep > 0 && known.is_none() && path.is_dir() {
            walk(&path, files, deep - 1);
        }
    }
}

/// The font in a file, which stays open for as long as this runs: only what
/// is read of it takes memory.
fn map(file: &Path) -> Option<FontRef<'static>> {
    let open = std::fs::File::open(file).ok()?;
    // SAFETY: a font that the system rewrites while it is read would give
    // wrong letters, not wrong memory: every read is checked against its end.
    // Packages replace files, they do not write over them.
    let map: &'static Mmap = Box::leak(Box::new(unsafe { Mmap::map(&open) }.ok()?));
    FontRef::from_index(map, 0)
}

fn load(file: &Path, bold: bool) -> Option<Face> {
    let font = map(file)?;
    let axis = font
        .variations()
        .find_by_tag(swash::tag_from_bytes(b"wght"));
    Some(Face {
        font,
        weight: axis.map(|a| {
            let weight: f32 = if bold { 700.0 } else { 400.0 };
            weight.clamp(a.min_value(), a.max_value())
        }),
    })
}

/// The family kitty writes with, from its settings and what they include.
fn kitty_family() -> Option<String> {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    let dir = set("KITTY_CONFIG_DIRECTORY")
        .map(PathBuf::from)
        .or_else(|| set("XDG_CONFIG_HOME").map(|c| PathBuf::from(c).join("kitty")))
        .or_else(|| set("HOME").map(|h| PathBuf::from(h).join(".config/kitty")))?;
    let mut family = None;
    kitty_file(&dir.join("kitty.conf"), &mut family, 4);
    family
}

fn kitty_file(path: &Path, family: &mut Option<String>, deep: usize) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    for line in text.lines() {
        let Some((key, value)) = line.trim().split_once(char::is_whitespace) else {
            continue;
        };
        let value = value.trim();
        match key {
            "include" if deep > 0 => {
                let other = match (value.strip_prefix("~/"), std::env::var_os("HOME")) {
                    (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
                    _ => path.with_file_name(value),
                };
                kitty_file(&other, family, deep - 1);
            }
            "font_family" => *family = kitty_value(value),
            _ => {}
        }
    }
}

/// `JetBrainsMono Nerd Font`, or `family="JetBrains Mono" style=...`.
fn kitty_value(value: &str) -> Option<String> {
    let name = match value.split_once("family=") {
        Some((_, rest)) => match rest.strip_prefix('"') {
            Some(quoted) => quoted.split('"').next()?,
            None => rest.split_whitespace().next()?,
        },
        None => value,
    };
    (!matches!(name, "" | "monospace" | "auto")).then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_font_kitty_says() {
        for (value, name) in [
            ("JetBrainsMono Nerd Font", Some("JetBrainsMono Nerd Font")),
            ("family=\"Fira Code\" style=Light", Some("Fira Code")),
            ("family=Hack", Some("Hack")),
            ("monospace", None),
        ] {
            assert_eq!(kitty_value(value).as_deref(), name);
        }
        let dir = std::env::temp_dir().join(format!("nosh-kitty-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("more")).unwrap();
        std::fs::write(dir.join("kitty.conf"), "font_size 9\ninclude more/a.conf\n").unwrap();
        std::fs::write(
            dir.join("more/a.conf"),
            "# font_family no\nfont_family   Hack Nerd Font\ninclude a.conf\n",
        )
        .unwrap();
        let mut family = None;
        kitty_file(&dir.join("kitty.conf"), &mut family, 4);
        assert_eq!(family.as_deref(), Some("Hack Nerd Font"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
