//! The four steps: what each one shows and what its keys do.

use crate::keys::Key;
use nosh_config::section::{Piece, prompt};
use nosh_config::{Accent, Color, Config, Depth, Mode, Store, Style, Token};
use nosh_preview::{ACCENTS, Editor, Preview, arrange, say};
use nosh_prompt::Canvas;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Stay,
    Done,
    /// Without writing anything.
    Left,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Layout,
    Past,
    Pieces,
    Accent,
}

const STEPS: [Step; 4] = [Step::Layout, Step::Past, Step::Pieces, Step::Accent];
/// The widest it is drawn: what the design has.
const COLUMNS: usize = 80;
/// Before each option: the bar, its number and the air.
const NUMBER: usize = 5;
const PER_ROW: usize = 4;

pub struct Steps {
    at: usize,
    draft: Config,
    order: Vec<Piece>,
    /// The piece the bar is at.
    piece: usize,
    nosbar: Accent,
    system: Mode,
    depth: Depth,
    canvas: Canvas,
}

/// The rows of a step, and which of them have to be seen.
struct Sheet {
    rows: Vec<String>,
    here: std::ops::Range<usize>,
}

impl Steps {
    pub fn new(editor: &Editor, store: &Store, system: Mode, depth: Depth, canvas: Canvas) -> Self {
        Self {
            at: 0,
            draft: editor.config().clone(),
            order: arrange(&editor.config().prompt.pieces),
            piece: 0,
            nosbar: editor.nosbar(store),
            system,
            depth,
            canvas,
        }
    }

    /// Writes what was chosen, and only that.
    pub fn write(&self, editor: &mut Editor) -> bool {
        let draft = self.draft.clone();
        editor.choose(|config| {
            config.prompt.layout = draft.prompt.layout;
            config.prompt.past = draft.prompt.past;
            config.prompt.pieces = draft.prompt.pieces;
            config.look.accent = draft.look.accent;
        });
        editor.trouble().is_none()
    }

    // ------------------------------------------------------------ keys

    pub fn press(&mut self, key: Key) -> Next {
        match key {
            Key::Quit => return Next::Left,
            Key::Escape if self.at == 0 => return Next::Left,
            Key::Escape => self.at -= 1,
            Key::Enter if self.at + 1 == STEPS.len() => return Next::Done,
            Key::Enter => self.at += 1,
            _ => match STEPS[self.at] {
                Step::Layout => {
                    let now = place(prompt::LAYOUT, self.draft.prompt.layout);
                    self.draft.prompt.layout = prompt::LAYOUT[among(4, now, key)].1;
                }
                Step::Past => {
                    let now = place(prompt::PAST, self.draft.prompt.past);
                    self.draft.prompt.past = prompt::PAST[among(4, now, key)].1;
                }
                Step::Pieces => self.press_piece(key),
                Step::Accent => self.press_accent(key),
            },
        }
        Next::Stay
    }

    fn press_piece(&mut self, key: Key) {
        let last = self.order.len() - 1;
        let piece = self.order[self.piece];
        match key {
            Key::Space => {
                let on = self.draft.prompt.pieces.clone();
                self.keep(|p| on.contains(&p) != (p == piece));
            }
            Key::Raise if self.piece > 0 => self.swap(self.piece - 1),
            Key::Lower if self.piece < last => self.swap(self.piece + 1),
            Key::Raise | Key::Lower => {}
            _ => self.piece = among(last + 1, self.piece, key),
        }
    }

    fn swap(&mut self, to: usize) {
        self.order.swap(self.piece, to);
        self.piece = to;
        let on = self.draft.prompt.pieces.clone();
        self.keep(|p| on.contains(&p));
    }

    fn keep(&mut self, keep: impl Fn(Piece) -> bool) {
        let order = self.order.iter().copied();
        self.draft.prompt.pieces = order.filter(|p| keep(*p)).collect();
    }

    fn press_accent(&mut self, key: Key) {
        let count = ACCENTS.len();
        let to = match (self.accent(), key) {
            // A color written by hand is none of these.
            (None, _) => 0,
            (Some(at), Key::Up) => at.checked_sub(PER_ROW).unwrap_or(at),
            (Some(at), Key::Down) if at + PER_ROW < count => at + PER_ROW,
            (Some(at), Key::Left) => at.saturating_sub(1),
            (Some(at), Key::Right) => (at + 1).min(count - 1),
            (Some(at), _) => at,
        };
        if matches!(key, Key::Up | Key::Down | Key::Left | Key::Right) {
            self.draft.look.accent = Accent::parse(ACCENTS[to].0).unwrap_or_default();
        }
    }

    fn accent(&self) -> Option<usize> {
        let name = self.draft.look.accent.name();
        ACCENTS.iter().position(|a| a.0 == name)
    }

    // ------------------------------------------------------------ drawing

    /// The rows of the step, no more than fit.
    pub fn rows(&self, columns: usize, rows: usize) -> Vec<String> {
        let columns = columns.min(COLUMNS);
        let preview = self.preview(self.draft.look.accent, columns);
        let pen = Pen { preview: &preview };
        let mut sheet = Sheet {
            rows: vec![self.progress(&pen), String::new()],
            here: 0..0,
        };
        let keys = match STEPS[self.at] {
            Step::Layout => self.layouts(&pen, &mut sheet, columns),
            Step::Past => self.pasts(&pen, &mut sheet, columns),
            Step::Pieces => self.pieces(&pen, &mut sheet),
            Step::Accent => self.accents(&pen, &mut sheet, columns),
        };
        let keys: Vec<String> = keys.iter().map(|k| pen.arrows(k)).collect();
        sheet
            .rows
            .push(format!("  {}", pen.ink(&keys.join("   "), Token::Faint)));
        cut(sheet, rows)
    }

    fn preview(&self, accent: Accent, columns: usize) -> Preview {
        let mut config = self.draft.clone();
        config.look.accent = match accent {
            Accent::Nosbar => self.nosbar,
            accent => accent,
        };
        let canvas = Canvas {
            columns,
            ..self.canvas
        };
        Preview::new(&config, self.system, self.depth, canvas)
    }

    /// The ghost eats a dot at each step.
    fn progress(&self, pen: &Pen<'_>) -> String {
        let dot = format!(" {} ", pen.ink(pen.sign("•", "."), Token::Dim));
        format!(
            "{}{}{}",
            "   ".repeat(self.at),
            pen.ink(pen.sign("\u{f165d} ", "> "), Token::Accent),
            dot.repeat(STEPS.len() - 1 - self.at)
        )
    }

    fn layouts(&self, pen: &Pen<'_>, sheet: &mut Sheet, columns: usize) -> Vec<String> {
        for (n, (_, layout)) in prompt::LAYOUT.iter().enumerate() {
            let inside = pen.preview.wide(columns.saturating_sub(NUMBER));
            let inside = inside.with(|c| c.prompt.layout = *layout);
            let mut rows = vec![inside.past("ls scans", "14:30")];
            rows.extend(inside.working("nmap -sV $TARGET"));
            pen.option(sheet, n, rows, *layout == self.draft.prompt.layout);
        }
        vec!["↑↓".into(), say("enter").into()]
    }

    fn pasts(&self, pen: &Pen<'_>, sheet: &mut Sheet, columns: usize) -> Vec<String> {
        for (n, (_, past)) in prompt::PAST.iter().enumerate() {
            let inside = pen.preview.wide(columns.saturating_sub(NUMBER));
            let inside = inside.with(|c| c.prompt.past = *past);
            let rows = vec![
                inside.past("ls scans", "14:30"),
                "full.nmap  web.nmap".to_owned(),
                inside.past("nmap -sV $TARGET", "14:32"),
            ];
            pen.option(sheet, n, rows, *past == self.draft.prompt.past);
        }
        vec!["↑↓".into(), say("enter").into()]
    }

    fn pieces(&self, pen: &Pen<'_>, sheet: &mut Sheet) -> Vec<String> {
        for (n, piece) in self.order.iter().enumerate() {
            let on = self.draft.prompt.pieces.contains(piece);
            let here = n == self.piece;
            let ink = if on { Token::Text } else { Token::Dim };
            let eye = if on {
                pen.sign("\u{f06d0} ", "x ")
            } else {
                pen.sign("\u{f06d1} ", "- ")
            };
            let name = format!("{:<12}", say(name(*piece)));
            let name = if here {
                pen.bold(&name, ink)
            } else {
                pen.ink(&name, ink)
            };
            let said = if on {
                pen.preview.piece(*piece)
            } else {
                String::new()
            };
            if here {
                sheet.here = sheet.rows.len()..sheet.rows.len() + 1;
            }
            sheet.rows.push(format!(
                "{} {}  {name}{said}",
                pen.bar(here),
                pen.ink(eye, ink)
            ));
        }
        sheet.rows.push(String::new());
        sheet.rows.extend(pen.preview.everything());
        sheet.rows.push(String::new());
        vec![
            "↑↓".into(),
            say("espacio").into(),
            format!("{} ↑↓", say("shift")),
            say("enter").into(),
        ]
    }

    fn accents(&self, pen: &Pen<'_>, sheet: &mut Sheet, columns: usize) -> Vec<String> {
        let now = self.accent();
        for (row, names) in ACCENTS.chunks(PER_ROW).enumerate() {
            let mut line = String::new();
            for (n, (key, name)) in names.iter().enumerate() {
                let at = row * PER_ROW + n;
                let here = now == Some(at);
                if here {
                    sheet.here = sheet.rows.len()..sheet.rows.len() + 1;
                }
                let own = self.preview(Accent::parse(key).unwrap_or_default(), columns);
                let own = Pen { preview: &own };
                let ghost = own.ink(own.sign("\u{f165d} ", "o "), Token::Accent);
                let name = format!("{:<13}", say(name));
                let name = if here {
                    pen.bold(&name, Token::Text)
                } else {
                    pen.ink(&name, Token::Text)
                };
                line.push_str(&format!("{} {ghost} {name}", pen.bar(here)));
            }
            sheet.rows.push(line);
        }
        sheet.rows.push(String::new());
        let line = "nxc smb 10.10.11.42 -u svc_web -p Otono2026 >> loot/smb.txt";
        sheet.rows.push(pen.preview.past(line, "14:32"));
        sheet.rows.push(String::new());
        sheet.rows.extend(pen.preview.failed("nmap -sV $TARGET"));
        sheet.rows.push(String::new());
        vec!["←↑↓→".into(), say("enter").into()]
    }
}

fn name(piece: Piece) -> &'static str {
    match piece {
        Piece::Result => "Resultado",
        Piece::Machine => "Máquina",
        Piece::Dir => "Carpeta",
        Piece::Git => "Git",
        Piece::Vpn => "VPN",
        Piece::Target => "Target",
    }
}

fn place<T: PartialEq>(names: &[(&str, T)], now: T) -> usize {
    names.iter().position(|n| n.1 == now).unwrap_or(0)
}

/// Where a key takes from `at`, among `count`.
fn among(count: usize, at: usize, key: Key) -> usize {
    match key {
        Key::Up | Key::Left => at.saturating_sub(1),
        Key::Down | Key::Right => (at + 1).min(count - 1),
        Key::Number(n) if n < count => n,
        _ => at,
    }
}

/// In a terminal that is too short, the part where one is.
fn cut(sheet: Sheet, most: usize) -> Vec<String> {
    let count = sheet.rows.len();
    if count <= most {
        return sheet.rows;
    }
    let from = sheet.here.end.saturating_sub(most).min(sheet.here.start);
    // As little as is needed, and never past the end.
    let from = if sheet.here.end <= most { 0 } else { from };
    let from = from.min(count - most);
    sheet.rows.into_iter().skip(from).take(most).collect()
}

struct Pen<'a> {
    preview: &'a Preview,
}

impl Pen<'_> {
    fn style(&self, text: &str, token: Token, bold: bool) -> String {
        let theme = &self.preview.theme;
        let style = Style {
            fg: theme.palette.color(token),
            bg: Color::Default,
            bold,
            ..Style::default()
        };
        format!("{}{text}\x1b[0m", style.sgr(theme.depth))
    }

    fn ink(&self, text: &str, token: Token) -> String {
        self.style(text, token, false)
    }

    fn bold(&self, text: &str, token: Token) -> String {
        self.style(text, token, true)
    }

    fn sign<'t>(&self, picture: &'t str, plain: &'t str) -> &'t str {
        if self.preview.canvas.pictures {
            picture
        } else {
            plain
        }
    }

    fn arrows(&self, text: &str) -> String {
        if self.preview.canvas.pictures {
            return text.to_owned();
        }
        text.replace("←↑↓→", "<^v>").replace("↑↓", "^v")
    }

    fn bar(&self, here: bool) -> String {
        if here {
            self.ink(self.sign("▌", "|"), Token::Accent)
        } else {
            " ".to_owned()
        }
    }

    /// An option with its number. The bar goes down all of its rows.
    fn option(&self, sheet: &mut Sheet, n: usize, rows: Vec<String>, here: bool) {
        let start = sheet.rows.len();
        for (at, row) in rows.into_iter().enumerate() {
            let number = (n + 1).to_string();
            let number = match (at, here) {
                (0, true) => self.bold(&number, Token::Accent),
                (0, false) => self.ink(&number, Token::Dim),
                _ => " ".to_owned(),
            };
            sheet
                .rows
                .push(format!("{} {number}  {row}", self.bar(here)));
        }
        if here {
            sheet.here = start..sheet.rows.len();
        }
        sheet.rows.push(String::new());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nosh_config::File;
    use nosh_config::section::{Layout, Past};
    use std::path::PathBuf;

    fn start(name: &str, text: &str) -> (Editor, Steps) {
        let dir = std::env::temp_dir().join(format!("nosh-wizard-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, text).unwrap();
        let editor = Editor::new(File::open(&path).unwrap());
        let store = Store::new(Some(path));
        let canvas = Canvas::default();
        let steps = Steps::new(&editor, &store, Mode::Dark, Depth::True, canvas);
        (editor, steps)
    }

    fn end(editor: &Editor) -> String {
        let path = PathBuf::from(editor.path());
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
        text
    }

    #[test]
    fn it_writes_what_was_chosen_and_nothing_else() {
        let (mut editor, mut steps) = start("write", "# Mine.\nmark = \"logo\"\n");
        let keys = [
            Key::Number(2),
            Key::Enter,
            Key::Down,
            Key::Enter,
            Key::Down,
            Key::Down,
            Key::Down,
            Key::Space,
            Key::Lower,
            Key::Enter,
            Key::Down,
        ];
        for key in keys {
            assert_eq!(steps.press(key), Next::Stay, "{key:?}");
        }
        assert_eq!(steps.draft.prompt.layout, Layout::Above);
        assert_eq!(steps.draft.prompt.past, Past::Dot);
        assert_eq!(steps.press(Key::Enter), Next::Done);
        assert!(steps.write(&mut editor));
        let want = "\
# Mine.
mark = \"logo\"
accent = \"teal\"
layout = \"above\"
pieces = [\"result\", \"machine\", \"dir\", \"vpn\", \"target\"]
past = \"dot\"
";
        assert_eq!(end(&editor), want);
    }

    #[test]
    fn one_can_go_back_and_leave() {
        let (editor, mut steps) = start("leave", "");
        steps.press(Key::Down);
        steps.press(Key::Enter);
        assert_eq!(steps.press(Key::Escape), Next::Stay);
        assert_eq!(steps.draft.prompt.layout, Layout::Side);
        assert_eq!(steps.press(Key::Escape), Next::Left);
        steps.press(Key::Enter);
        assert_eq!(steps.press(Key::Quit), Next::Left);
        assert_eq!(end(&editor), "");
    }

    #[test]
    fn a_color_written_by_hand_stays_if_nobody_touches_it() {
        let (mut editor, mut steps) = start("hand", "accent = \"#ff8800\"\n");
        for _ in 0..3 {
            steps.press(Key::Enter);
        }
        assert_eq!(steps.accent(), None);
        assert_eq!(steps.press(Key::Enter), Next::Done);
        assert!(steps.write(&mut editor));
        steps.press(Key::Right);
        assert_eq!(steps.accent(), Some(0));
        assert_eq!(end(&editor), "accent = \"#ff8800\"\n");
    }

    #[test]
    fn it_fits_in_a_small_terminal() {
        let (editor, mut steps) = start("small", "");
        for _ in 0..4 {
            assert!(steps.rows(80, 100).len() <= 24, "step {}", steps.at);
            for rows in [1, 5, 10, 24] {
                assert!(steps.rows(80, rows).len() <= rows);
            }
            steps.press(Key::Enter);
            steps.at = steps.at.min(3);
        }
        steps.at = 1;
        for n in 0..4 {
            steps.press(Key::Number(n));
            let rows = steps.rows(80, 8).join("\n");
            assert!(
                rows.contains(&format!("m{}\x1b", n + 1)),
                "option {n}: {rows}"
            );
        }
        steps.rows(10, 3);
        end(&editor);
    }
}
