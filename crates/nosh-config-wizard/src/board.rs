//! The screen of the wizard: the prompt as it is going to be, the things that
//! can be in it, each with its box, and a few choices for how it looks, each
//! one drawn. What a key does is seen in the prompt at once.

use crate::keys::Key;
use crate::pen::{Letters, Pen, Sheet, strip, underline};
use nosh_config::describe::{self, Setting, TYPED};
use nosh_config::section::Piece;
use nosh_config::section::piece::PIECES;
use nosh_config::section::shape::{Charset, Ends, Fill, Icons, Layout, Reshape, Rows, Sign};
use nosh_config::{Accent, Color, Config, Depth, Mode, Store, Style, Token};
use nosh_preview::{Editor, Preview, clip, in_ours, menu, title};
use nosh_prompt::draw::{Place, with_ascii};
use nosh_prompt::text::width;
use nosh_prompt::{Canvas, Facts, draw, scenes};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Stay,
    Done,
    /// Without writing anything.
    Left,
}

/// What the terminal has said by itself, and so is not asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Known {
    pub background: bool,
    pub font: bool,
    /// It understands nothing but ASCII.
    pub ascii: bool,
}

/// What most people want, in this order. The rest is found.
const COMMON: &[Piece] = &[
    Piece::Dir,
    Piece::Git,
    Piece::Vpn,
    Piece::Target,
    Piece::Time,
    Piece::Took,
    Piece::Result,
    Piece::Machine,
];

/// What is chosen of the look, in this order.
const LOOK: &[&str] = &[
    "joint", "sign", "mark", "icons", "fill", "rows", "palette", "theme",
];

/// The fonts there can be, for who has to say which one looks right.
const FONTS: &[(&str, &str)] = &[
    ("auto", "Nerd Font"),
    ("nerd2", "Nerd Font 2"),
    ("unicode", "Unicode"),
    ("ascii", "ASCII"),
];

/// The widest it is drawn.
const COLUMNS: usize = 100;
/// The cells of a name, and those before it: the bar and the box.
const NAME: usize = 18;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    /// What the font can draw, when the terminal does not say.
    Font,
    Main,
    /// All the pieces there are, or the ones that sound like what is written.
    Search,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    Piece(Piece),
    /// To the pieces that are not seen.
    More,
    /// A setting of the look, by its key.
    Look(&'static str),
    /// The aliases of the tools, all of them or none.
    Aliases,
}

/// One of the values of a setting, and how it is seen.
struct Offer {
    value: String,
    drawn: String,
}

pub struct Board {
    /// There were no settings: all of it is written.
    new: bool,
    ascii: bool,
    before: Config,
    draft: Config,
    view: View,
    at: usize,
    /// What is looked for.
    search: String,
    /// What is being typed in a setting, and the settings before it.
    typing: Option<(String, Config)>,
    /// The pieces that are seen without looking for them.
    seen: Vec<Piece>,
    known: Known,
    nosbar: Accent,
    system: Mode,
    depth: Depth,
    canvas: Canvas,
}

impl Board {
    /// `new`: there are no settings yet, and it starts from the least.
    pub fn new(
        editor: &Editor,
        store: &Store,
        new: bool,
        known: Known,
        system: Mode,
        depth: Depth,
        canvas: Canvas,
    ) -> Self {
        let mut draft = editor.config().clone();
        if new {
            describe::minimal(&mut draft);
        }
        let ascii = known.ascii && draft.prompt.charset == Charset::Auto;
        if ascii {
            draft.prompt.charset = Charset::Ascii;
        }
        let ask = !known.font && draft.prompt.charset == Charset::Auto;
        let mut seen = COMMON.to_vec();
        seen.extend(draft.prompt.wanted().iter().filter(|p| !COMMON.contains(p)));
        Self {
            new,
            ascii,
            before: editor.config().clone(),
            draft,
            view: if ask { View::Font } else { View::Main },
            at: 0,
            search: String::new(),
            typing: None,
            seen,
            known,
            nosbar: editor.nosbar(store),
            system,
            depth,
            canvas,
        }
    }

    /// Writes what is different, and only that.
    pub fn write(&self, editor: &mut Editor) -> bool {
        let (draft, before) = (&self.draft, &self.before);
        if self.new || self.ascii || draft != before {
            editor.choose(|config| {
                config.prompt = draft.prompt.clone();
                config.look.palette.clone_from(&draft.look.palette);
                config.look.theme = draft.look.theme;
                if draft.tools != before.tools {
                    config.tools = draft.tools.clone();
                }
            });
        }
        editor.trouble().is_none()
    }

    // ------------------------------------------------------------ rows

    fn rows(&self) -> Vec<Row> {
        match self.view {
            View::Font => Vec::new(),
            View::Main => {
                let mut all: Vec<Row> = self.seen.iter().copied().map(Row::Piece).collect();
                all.push(Row::More);
                let look = LOOK.iter().copied().filter(|key| self.offered(key));
                all.extend(look.map(Row::Look));
                if describe::aliases().next().is_some() {
                    all.push(Row::Aliases);
                }
                all
            }
            View::Search => self.found().into_iter().map(Row::Piece).collect(),
        }
    }

    /// Every piece, by group, or the ones that are like what is written.
    fn found(&self) -> Vec<Piece> {
        let mut none = self.draft.clone();
        describe::place(&mut none, Some(Default::default()));
        let mut all = menu::spare(&none, None, &self.search);
        all.retain(|piece| !self.mute(*piece));
        all
    }

    /// One that says what it is told to is written in the window or in the
    /// file: here it would say nothing.
    fn mute(&self, piece: Piece) -> bool {
        nosh_prompt::piece::lacks(&self.draft.prompt, piece)
    }

    /// Whether there is something to see in a setting as the rest is.
    fn offered(&self, key: &str) -> bool {
        match key {
            "mark" | "icons" => self.letters() != Letters::Ascii,
            // The terminal has said it.
            "theme" => !self.known.background,
            _ => true,
        }
    }

    fn count(&self) -> usize {
        match self.view {
            View::Font => FONTS.len(),
            _ => self.rows().len(),
        }
    }

    // ------------------------------------------------------------ keys

    pub fn press(&mut self, key: Key) -> Next {
        if key == Key::Quit {
            return Next::Left;
        }
        match key {
            Key::Up => self.go(self.at.saturating_sub(1)),
            Key::Down => self.go((self.at + 1).min(self.count().saturating_sub(1))),
            _ => match self.view {
                View::Font => return self.press_font(key),
                View::Main => return self.press_main(key),
                View::Search => self.press_search(key),
            },
        }
        Next::Stay
    }

    fn go(&mut self, at: usize) {
        self.at = at;
        self.typing = None;
    }

    fn press_font(&mut self, key: Key) -> Next {
        let at = match key {
            Key::Enter | Key::Space => self.at,
            Key::Letter(c @ '1'..='9') => c as usize - '1' as usize,
            Key::Escape => return Next::Left,
            _ => return Next::Stay,
        };
        if let Some((value, _)) = FONTS.get(at) {
            self.put("charset", value);
            self.view = View::Main;
            self.at = 0;
        }
        Next::Stay
    }

    fn press_main(&mut self, key: Key) -> Next {
        let Some(row) = self.rows().get(self.at).copied() else {
            return Next::Stay;
        };
        match (row, key) {
            (Row::More, Key::Space | Key::Enter | Key::Right) => self.find(""),
            (_, Key::Enter) => return Next::Done,
            (_, Key::Escape) => return Next::Left,
            (Row::Piece(piece), Key::Space) => self.toggle(piece),
            (Row::Piece(piece), Key::Left) => self.shift(piece, false),
            (Row::Piece(piece), Key::Right) => self.shift(piece, true),
            (Row::Look(key), Key::Left) => self.turn(key, false),
            (Row::Look(key), Key::Right | Key::Space) => self.turn(key, true),
            (Row::Look(key), Key::Letter(c)) if types(key) => self.type_in(key, c),
            (Row::Look(key), Key::Delete) if types(key) => self.take_back(key),
            (Row::Aliases, Key::Space | Key::Left | Key::Right) => {
                let on = self.aliases() != Some(true);
                for alias in describe::aliases() {
                    self.put(alias.key, if on { "true" } else { "false" });
                }
            }
            (Row::Piece(_) | Row::More, Key::Letter('/')) => self.find(""),
            (Row::Piece(_) | Row::More, Key::Letter(c)) => {
                self.find(c.encode_utf8(&mut [0; 4]));
            }
            _ => {}
        }
        Next::Stay
    }

    fn press_search(&mut self, key: Key) {
        let row = self.rows().get(self.at).copied();
        match (key, row) {
            (Key::Escape | Key::Enter, _) => self.back(),
            (Key::Delete, _) if self.search.is_empty() => self.back(),
            (Key::Delete, _) => {
                self.search.pop();
                self.at = 0;
            }
            (Key::Letter(c), _) => {
                self.search.push(c);
                self.at = 0;
            }
            (Key::Space, Some(Row::Piece(piece))) => self.toggle(piece),
            (Key::Left, Some(Row::Piece(piece))) => self.shift(piece, false),
            (Key::Right, Some(Row::Piece(piece))) => self.shift(piece, true),
            _ => {}
        }
    }

    fn find(&mut self, text: &str) {
        self.view = View::Search;
        text.clone_into(&mut self.search);
        self.at = 0;
    }

    fn back(&mut self) {
        // To the one that was there, if it is seen now.
        let piece = self.rows().get(self.at).copied();
        self.view = View::Main;
        let rows = self.rows();
        let at = rows.iter().position(|row| Some(*row) == piece);
        self.at = at
            .or_else(|| rows.iter().position(|row| *row == Row::More))
            .unwrap_or(0);
    }

    fn put(&mut self, key: &str, value: &str) -> bool {
        let new = describe::set(&self.draft, key, value);
        let well = new.is_ok();
        self.draft = new.unwrap_or_else(|_| self.draft.clone());
        well
    }

    fn is_in(&self, piece: Piece) -> bool {
        self.draft.prompt.wanted().contains(&piece)
    }

    /// Puts a piece in its natural place, or takes it out.
    fn toggle(&mut self, piece: Piece) {
        let to = (!self.is_in(piece)).then(|| self.home(piece));
        self.draft = menu::put(&self.draft, piece, to);
        // Written by hand in its table, it would never be seen.
        if !self.seen.contains(&piece) {
            self.seen.push(piece);
        }
    }

    /// Where a piece is put: at the end of its side, or before the ones of the
    /// usual order that go after it.
    fn home(&self, piece: Piece) -> (usize, usize) {
        let (side, at) = menu::home(&self.draft, piece);
        let order = |p: &Piece| ORDER.iter().position(|o| o == p);
        let Some(mine) = order(&piece) else {
            return (side, at);
        };
        let there = &menu::sides(&self.draft)[side];
        let after = there
            .iter()
            .position(|p| order(p).is_some_and(|o| o > mine));
        (side, after.unwrap_or(at))
    }

    /// One place along the line: through the end of a side, to the next one.
    fn shift(&mut self, piece: Piece, right: bool) {
        let sides = menu::sides(&self.draft);
        let find = |side: &Vec<Piece>| side.iter().position(|p| *p == piece);
        let place = sides.iter().enumerate();
        let Some((side, at)) = place.into_iter().find_map(|(n, s)| Some((n, find(s)?))) else {
            return;
        };
        let to = match (right, at) {
            (true, at) if at + 1 < sides[side].len() => (side, at + 1),
            (true, _) if side + 1 < menu::has_sides(&self.draft) => (side + 1, 0),
            (false, at) if at > 0 => (side, at - 1),
            (false, _) if side > 0 => (side - 1, usize::MAX),
            _ => return,
        };
        let new = menu::put(&self.draft, piece, Some(to));
        // What comes and goes as one types cannot be before the command.
        if menu::sides(&new) != sides {
            self.draft = new;
        }
    }

    /// The next value of a setting, or the one before.
    fn turn(&mut self, key: &'static str, next: bool) {
        self.typing = None;
        let offers = self.offers(key);
        let now = self.now(key, &offers);
        let to = match (now, next) {
            (Some(at), true) => (at + 1).min(offers.len() - 1),
            (Some(at), false) => at.saturating_sub(1),
            (None, _) => 0,
        };
        let Some(offer) = offers.get(to).filter(|_| now != Some(to)) else {
            return;
        };
        self.put(key, &offer.value);
        if key == "fill" {
            // With what is behind them, they end as the font lets them.
            let round = offer.value != "none" && self.letters() == Letters::Nerd;
            let ends = round.then_some(Ends::Round);
            let own = self.draft.prompt.layout.shape().ends;
            self.draft.prompt.reshape.ends = ends.filter(|e| *e != own);
        }
    }

    /// Any text, in the settings that take it. What does not fit is not taken.
    fn type_in(&mut self, key: &'static str, c: char) {
        let (mut text, before) = self
            .typing
            .take()
            .unwrap_or_else(|| (String::new(), self.draft.clone()));
        let old = text.clone();
        text.push(c);
        let text = if self.put(key, &text) { text } else { old };
        self.typing = Some((text, before));
    }

    fn take_back(&mut self, key: &'static str) {
        let Some((mut text, before)) = self.typing.take() else {
            return;
        };
        text.pop();
        if text.is_empty() {
            self.draft = before;
            return;
        }
        self.put(key, &text);
        self.typing = Some((text, before));
    }

    /// Whether the aliases are on; nothing, when only some are.
    fn aliases(&self) -> Option<bool> {
        let of = |s: &Setting| describe::get(&self.draft, s.key);
        let mut all = describe::aliases().map(|s| of(s).as_deref() == Some("true"));
        let first = all.next()?;
        all.all(|on| on == first).then_some(first)
    }

    // ------------------------------------------------------------ values

    /// What is offered of a setting, and at the end what it has, when that is
    /// something else.
    fn offers(&self, key: &'static str) -> Vec<Offer> {
        let preview = self.preview(&self.draft, 80);
        let pen = self.pen(&preview);
        let mut all: Vec<Offer> = Vec::new();
        let mut add = |value: &str, drawn: String| {
            if !all.iter().any(|o| strip(&o.drawn) == strip(&drawn)) || key == "palette" {
                all.push(Offer {
                    value: value.to_owned(),
                    drawn,
                });
            }
        };
        let none = || pen.plain(in_ours(["nada", "none"]));
        let typed = TYPED.iter().find(|t| t.0 == key).map_or(&[][..], |t| t.1);
        let typed = typed
            .iter()
            .filter(|text| pen.letters != Letters::Ascii || text.is_ascii());
        match key {
            "joint" => {
                add("space", none());
                typed.for_each(|text| add(text, (*text).to_owned()));
                if pen.letters == Letters::Nerd {
                    for (name, drawn) in SHAPES {
                        add(name, (*drawn).to_owned());
                    }
                }
            }
            "sign" => typed.for_each(|text| add(text, (*text).to_owned())),
            "mark" => {
                add("none", none());
                // The drawings of the font take two cells.
                let ghost = if pen.letters == Letters::Nerd {
                    "\u{f165d} "
                } else {
                    "ᗣ"
                };
                add("ghost", pen.ink(ghost, Token::Accent));
                if pen.letters == Letters::Nerd {
                    let logo = format!("{} ", self.canvas.logo);
                    add("logo", pen.ink(&logo, Token::Accent));
                }
            }
            "icons" => {
                add("none", "main".to_owned());
                add(
                    "few",
                    match pen.letters {
                        Letters::Nerd => "\u{f126} main".to_owned(),
                        _ => "⎇ main".to_owned(),
                    },
                );
            }
            "fill" => {
                let names = [
                    ("none", ["texto", "text"], None),
                    ("soft", ["suave", "soft"], Some(Token::Box)),
                    ("solid", ["lleno", "solid"], Some(Token::Mine)),
                ];
                // None of a few colors is a quiet background, and the engine
                // draws none.
                let depth = preview.theme.depth;
                let few = preview.theme.palette.mode == Mode::Ansi
                    || matches!(depth, Depth::None | Depth::Ansi8 | Depth::Ansi16);
                let soft = self.draft.prompt.shape().fill == Fill::Soft;
                for (value, name, behind) in names {
                    if value == "soft" && few && !soft {
                        continue;
                    }
                    add(value, self.over(&preview, in_ours(name), behind));
                }
            }
            "rows" => {
                add("one", in_ours(["uno", "one"]).to_owned());
                add("above", in_ours(["dos", "two"]).to_owned());
            }
            _ => {
                let setting = describe::settings().find(|s| s.key == key);
                for choice in setting.map_or(&[][..], |s| s.choices) {
                    let drawn = if key == "palette" {
                        self.dots(choice.value)
                    } else {
                        pen.plain(in_ours(choice.title)).to_lowercase()
                    };
                    add(choice.value, drawn);
                }
            }
        }
        // Written by hand, or being typed.
        let own = self.value(key);
        if let Some(own) = own.filter(|own| !all.iter().any(|o| o.value == *own)) {
            let drawn = match (key, own.as_str()) {
                ("palette", _) => self.dots(&own),
                ("sign", "none") => none(),
                ("joint", "dot") => pen.sign("·", "-").to_owned(),
                ("joint", "bar" | "flat") => pen.sign("│", "|").to_owned(),
                ("joint", "slash") => "/".to_owned(),
                ("joint" | "sign", text) if pen.letters == Letters::Ascii => {
                    with_ascii(text, "?").into_owned()
                }
                _ => pen.plain(&own),
            };
            all.push(Offer { value: own, drawn });
        }
        all
    }

    /// The value a setting has, as it is offered here.
    fn value(&self, key: &str) -> Option<String> {
        let shape = self.draft.prompt.shape();
        // nosh's own is drawn as this one.
        if key == "sign" && shape.sign == Sign::Arrow {
            return Some(
                if self.letters() == Letters::Ascii {
                    ">"
                } else {
                    "❯"
                }
                .to_owned(),
            );
        }
        if key == "icons" && shape.icons == Icons::Many {
            return Some("few".to_owned());
        }
        let value = describe::get(&self.draft, key)?;
        if types(key) && self.letters() == Letters::Ascii {
            return Some(with_ascii(&value, "?").into_owned());
        }
        Some(value)
    }

    fn now(&self, key: &str, offers: &[Offer]) -> Option<usize> {
        let value = self.value(key)?;
        offers.iter().position(|offer| offer.value == value)
    }

    /// Three of the colors of a palette.
    fn dots(&self, palette: &str) -> String {
        let new = describe::set(&self.draft, "palette", palette);
        let preview = self.preview(new.as_ref().unwrap_or(&self.draft), 80);
        let dot = self.pen(&preview).sign("●", "#");
        let colors = [Token::Accent, Token::Mine, Token::String];
        colors.map(|color| preview.ink(dot, color, false)).concat()
    }

    /// A word over the background it says, where the terminal has it.
    fn over(&self, preview: &Preview, text: &str, behind: Option<Token>) -> String {
        let Some(behind) = behind else {
            return text.to_owned();
        };
        let bg = preview.color(behind);
        if bg == Color::Default || preview.theme.depth == Depth::Ansi8 {
            return format!("({text})");
        }
        let palette = &preview.theme.palette;
        let fg = match behind {
            Token::Box => palette.color(Token::Text),
            _ => palette.color(Token::Box),
        };
        let style = Style {
            fg,
            bg,
            ..Style::default()
        };
        format!("{} {text} \x1b[0m", style.sgr(preview.theme.depth))
    }

    // ------------------------------------------------------------ drawing

    /// With some settings, in so many columns.
    fn preview(&self, config: &Config, columns: usize) -> Preview {
        let mut config = config.clone();
        if config.look.accent == Accent::Nosbar {
            config.look.accent = self.nosbar;
        }
        let canvas = Canvas {
            columns,
            sample: true,
            ..self.canvas
        };
        Preview::new(&config, self.system, self.depth, canvas)
    }

    fn pen<'a>(&self, preview: &'a Preview) -> Pen<'a> {
        Pen {
            preview,
            letters: self.letters(),
        }
    }

    /// The signs around the prompt: only the ones that are known to be seen.
    fn letters(&self) -> Letters {
        match self.draft.prompt.charset {
            Charset::Ascii => Letters::Ascii,
            _ if !self.canvas.pictures => Letters::Ascii,
            _ if self.view == View::Font => Letters::Unicode,
            Charset::Unicode | Charset::Nerd2 => Letters::Unicode,
            Charset::Auto | Charset::Nerd => Letters::Nerd,
        }
    }

    /// Where the sample is, with something to say for each piece that is in: the
    /// same that its row says.
    fn facts(&self) -> Facts {
        let named = |name: &str| {
            let all = scenes::scenes();
            all.into_iter().find(|s| s.name == name).map(|s| s.facts)
        };
        let mut git = named("En un repo").and_then(|facts| facts.git);
        if let Some(git) = &mut git {
            git.head = nosh_prompt::facts::Head::Branch("main".to_owned());
        }
        let machine = self.is_in(Piece::Machine);
        Facts {
            git,
            took: self.is_in(Piece::Took).then_some(252),
            failed: self.is_in(Piece::Result).then_some(1),
            container: machine.then(|| "hacking".to_owned()),
            said: nosh_prompt::piece::samples(),
            ..named("Con target").unwrap_or_default()
        }
    }

    /// The prompt as the shell draws it, and in it, underlined, the piece one
    /// is at.
    fn live(&self, preview: &Preview, here: Option<Piece>) -> Vec<String> {
        let command = match preview.config.prompt.shape().rows {
            Rows::One => "ls",
            Rows::Above | Rows::Below => "nmap -sV $TARGET",
        };
        let (theme, canvas) = (&preview.theme, &preview.canvas);
        let drawn = draw(&self.facts(), &preview.config, theme, canvas);
        let used = width(command);
        let mut line = drawn.left.ansi(theme) + &preview.line(command);
        if let Some(right) = drawn.right_for(used, canvas) {
            let taken = drawn.at() + used + right.width() + canvas.indent;
            line.push_str(&" ".repeat(canvas.columns.saturating_sub(taken)));
            line.push_str(&right.ansi(theme));
        }
        let lines = |text: &nosh_prompt::text::Text| {
            let all = text.lines().map(|line| line.ansi(theme));
            all.collect::<Vec<_>>()
        };
        let mut rows: Vec<String> = drawn.above.iter().flat_map(lines).collect();
        rows.push(line);
        rows.extend(drawn.below.iter().flat_map(lines));
        let places = drawn.places(used, canvas);
        for Place { row, cells, .. } in places.iter().filter(|p| Some(p.piece) == here) {
            if let Some(text) = rows.get_mut(*row) {
                *text = underline(text, cells);
            }
        }
        rows
    }

    /// The rows of the screen, no more than fit.
    pub fn draw(&self, columns: usize, rows: usize) -> Vec<String> {
        let columns = columns.min(COLUMNS);
        let preview = self.preview(&self.draft, columns.saturating_sub(4));
        let pen = self.pen(&preview);
        let mut sheet = Sheet::default();
        if self.view == View::Font {
            self.draw_fonts(&pen, &mut sheet, columns);
            return sheet.cut(self.keys(&pen, columns), columns, rows);
        }
        let all = self.rows();
        let here = match all.get(self.at) {
            Some(Row::Piece(piece)) => Some(*piece),
            _ => None,
        };
        sheet.head.push(String::new());
        let live = self.live(&preview, here);
        sheet
            .head
            .extend(live.into_iter().map(|r| format!("  {r}")));
        let rule = pen.sign("─", "-").repeat(columns.saturating_sub(4));
        sheet
            .head
            .push(format!("  {}", pen.ink(&rule, Token::Faint)));
        if self.view == View::Search {
            let text = pen.bold(&self.search, Token::Text);
            let sign = pen.ink("/", Token::Accent);
            let cursor = pen.ink("_", Token::Accent);
            sheet.head.push(format!("  {sign} {text}{cursor}"));
        }
        let mut group = None;
        for (at, row) in all.iter().enumerate() {
            let here = at == self.at;
            let start = sheet.rows.len();
            // All of them are too many without the names of the groups.
            if let (View::Search, Row::Piece(piece)) = (self.view, row)
                && self.search.is_empty()
            {
                let mine = nosh_prompt::piece::kind(*piece).group;
                if group.replace(mine) != Some(mine) {
                    let name = menu::groups().find(|g| g.0 == mine).map_or("", |g| g.1);
                    let name = pen.ink(&pen.plain(name), Token::Dim);
                    sheet.rows.push(format!("  {name}"));
                }
            }
            if at > 0 && all[at - 1] == Row::More {
                sheet.rows.push(String::new());
            }
            let text = self.draw_row(&pen, *row, here, columns);
            sheet.rows.push(format!("{} {text}", pen.bar(here)));
            if here {
                sheet.here = start..sheet.rows.len();
            }
        }
        sheet.cut(self.keys(&pen, columns), columns, rows)
    }

    fn draw_row(&self, pen: &Pen<'_>, row: Row, here: bool, columns: usize) -> String {
        let name = |text: &str, on: bool| {
            let name = format!("{:<NAME$}", pen.plain(text));
            match (here, on) {
                (true, _) => pen.bold(&name, Token::Text),
                (_, true) => pen.ink(&name, Token::Text),
                _ => pen.ink(&name, Token::Soft),
            }
        };
        let check = |on: Option<bool>| match on {
            Some(true) => format!("[{}]", pen.bold("x", Token::Accent)),
            Some(false) => "[ ]".to_owned(),
            None => "[-]".to_owned(),
        };
        match row {
            Row::Piece(piece) => {
                let on = self.is_in(piece);
                let sample = pen.preview.piece(piece);
                let sample = if on {
                    sample
                } else {
                    pen.ink(&strip(&sample), Token::Dim)
                };
                let sample = clip(&sample, columns.saturating_sub(NAME + 9));
                format!("{} {}  {sample}", check(Some(on)), name(title(piece), on))
            }
            Row::More => {
                let rest = PIECES
                    .iter()
                    .map(|p| p.1)
                    .filter(|p| !self.seen.contains(p));
                let rest = rest.filter(|p| !self.mute(*p)).count();
                let rest = pen.ink(&rest.to_string(), Token::Dim);
                let more = pen.ink(pen.sign("›", ">"), Token::Accent);
                format!(" {more}  {}  {rest}", name(in_ours(["Más", "More"]), true))
            }
            Row::Look(key) => {
                let setting = describe::settings().find(|s| s.key == key);
                let title = NAMES.iter().find(|n| n.0 == key).map(|n| n.1);
                let title = title.or(setting.map(|s| s.title)).unwrap_or_default();
                let offers = self.offers(key);
                let now = self.now(key, &offers);
                let mut line = format!("{:<12}", pen.plain(in_ours(title)));
                line = if here {
                    pen.bold(&line, Token::Text)
                } else {
                    pen.ink(&line, Token::Soft)
                };
                for (at, offer) in offers.iter().enumerate() {
                    // By the signs too: not every terminal has colors.
                    if Some(at) == now {
                        let token = if here { Token::Accent } else { Token::Text };
                        let [open, close] = ["[", "]"].map(|sign| pen.bold(sign, token));
                        line.push_str(&format!("{open}{}{close}", offer.drawn));
                    } else {
                        line.push_str(&format!(" {} ", offer.drawn));
                    }
                }
                if key == "palette"
                    && let Some(choice) = now.and_then(|at| {
                        let all = setting.map_or(&[][..], |s| s.choices);
                        all.iter().find(|c| c.value == offers[at].value)
                    })
                {
                    line.push_str(&format!(" {}", pen.plain(in_ours(choice.title))));
                }
                if here && types(key) {
                    line.push_str(&pen.ink(" _", Token::Accent));
                }
                line
            }
            Row::Aliases => {
                let names = describe::aliases().map(|a| in_ours(a.title));
                let names = names.collect::<Vec<_>>().join(" ");
                let on = self.aliases();
                let names = pen.ink(&names, Token::Dim);
                format!("{} {}  {names}", check(on), name("Alias", on == Some(true)))
            }
        }
    }

    fn draw_fonts(&self, pen: &Pen<'_>, sheet: &mut Sheet, columns: usize) {
        let question = in_ours(describe::QUESTIONS[0].1);
        sheet.head = vec![
            String::new(),
            format!("  {}", pen.bold(&pen.plain(question), Token::Text)),
            String::new(),
        ];
        for (at, (value, name)) in FONTS.iter().enumerate() {
            let here = at == self.at;
            // A prompt with all the drawings there are, whatever one has.
            let mut config = self.draft.clone();
            config.prompt = nosh_config::section::Prompt {
                layout: Layout::Classic,
                reshape: Reshape {
                    icons: Some(Icons::Many),
                    fill: Some(Fill::Soft),
                    ends: Some(Ends::Round),
                    ..Reshape::default()
                },
                ..Default::default()
            };
            let config = describe::set(&config, "charset", value).unwrap_or(config);
            let preview = self.preview(&config, columns.saturating_sub(6));
            let start = sheet.rows.len();
            let key = pen.bold(
                &(at + 1).to_string(),
                if here { Token::Accent } else { Token::Soft },
            );
            let name = if here {
                pen.bold(name, Token::Text)
            } else {
                pen.ink(name, Token::Soft)
            };
            sheet.rows.push(format!("{} {key}  {name}", pen.bar(here)));
            for row in self.live(&preview, None) {
                sheet.rows.push(format!("{}    {row}", pen.bar(here)));
            }
            if here {
                sheet.here = start..sheet.rows.len();
            }
            if at + 1 < FONTS.len() {
                sheet.rows.push(String::new());
            }
        }
    }

    /// What the keys do where one is.
    fn keys(&self, pen: &Pen<'_>, columns: usize) -> String {
        let space = in_ours(["espacio", "space"]);
        let sides = pen.sign("←→", "<>");
        let toggle = |piece| {
            let on = self.is_in(piece);
            in_ours(if on { ["quita", "out"] } else { ["pone", "in"] })
        };
        let row = self.rows().get(self.at).copied();
        let mut keys: Vec<(&str, &str)> = Vec::new();
        if let Some(Row::Piece(piece)) = row {
            keys.push((space, toggle(piece)));
            if self.is_in(piece) {
                keys.push((sides, in_ours(["mueve", "moves"])));
            }
        }
        match (self.view, row) {
            (View::Font, _) => {
                keys.push(("1-4", ""));
                keys.push((pen.sign("↑↓ enter", "^v enter"), ""));
                keys.push(("esc", in_ours(["salir", "leave"])));
            }
            (View::Search, _) => keys.push(("esc", in_ours(["volver", "back"]))),
            (View::Main, row) => {
                match row {
                    Some(Row::Piece(_)) => keys.push(("a-z", in_ours(["busca", "search"]))),
                    Some(Row::More) => keys.push((space, in_ours(["todas", "all"]))),
                    Some(Row::Look(key)) => {
                        keys.push((sides, in_ours(["cambia", "changes"])));
                        if types(key) {
                            keys.push(("a-z", in_ours(["el tuyo", "your own"])));
                        }
                    }
                    Some(Row::Aliases) => keys.push((space, in_ours(["cambia", "changes"]))),
                    None => {}
                }
                if row != Some(Row::More) {
                    keys.push(("enter", in_ours(["guardar", "save"])));
                }
                keys.push(("esc", in_ours(["salir", "leave"])));
            }
        }
        let size = |with: bool| -> usize {
            let each = keys
                .iter()
                .map(|(key, does)| width(key) + 3 + if with { width(does) + 1 } else { 0 });
            each.sum()
        };
        // In little room, only the keys.
        let with = size(true) <= columns;
        let each = keys.iter().map(|(key, does)| {
            let does = if with { pen.plain(does) } else { String::new() };
            let key = pen.ink(&pen.plain(key), Token::Soft);
            if does.is_empty() {
                return key;
            }
            format!("{key} {}", pen.ink(&does, Token::Dim))
        });
        format!("  {}", each.collect::<Vec<_>>().join("   "))
    }
}

/// The order they have in a line when they are put in one by one.
const ORDER: &[Piece] = &[
    Piece::Machine,
    Piece::Dir,
    Piece::Git,
    Piece::Result,
    Piece::Took,
    Piece::Vpn,
    Piece::Target,
    Piece::Time,
];

/// The ones that only a Nerd Font has.
const SHAPES: &[(&str, &str)] = &[
    ("point", "\u{e0b1}"),
    ("round", "\u{e0b5}"),
    ("slant", "\u{e0bb}"),
];

/// The names of the settings here, where the usual one says little.
const NAMES: &[(&str, [&str; 2])] = &[
    ("joint", ["Separador", "Divider"]),
    ("sign", ["Símbolo", "Symbol"]),
    ("mark", ["Logo", "Logo"]),
    ("fill", ["Relleno", "Fill"]),
];

/// Whether a setting takes any text.
fn types(key: &str) -> bool {
    TYPED.iter().any(|typed| typed.0 == key)
}

#[cfg(test)]
mod tests;
