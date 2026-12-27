//! The questions: which ones there are, what each one shows and what its keys
//! do. None is written here: they are those of `nosh_config::describe`, in its
//! order.

use crate::keys::Key;
use nosh_config::describe::{self, ARRANGEMENTS, Part, QUESTIONS, SIDES, Shown};
use nosh_config::section::Piece;
use nosh_config::section::shape::Charset;
use nosh_config::{Accent, Config, Depth, Mode, Store, Token};
use nosh_preview::{Ask, Editor, Preview, in_ours, menu, title};
use nosh_prompt::Canvas;
use nosh_prompt::piece::Group;
use nosh_prompt::text::width;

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

#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    /// A setting, by its key.
    Ask(String),
    /// Where the pieces go, in one of the ways that are ready.
    Arrange,
    /// Or one by one.
    Lists,
    /// The aliases of the tools, all of them or none.
    Aliases,
    /// How it is left.
    End,
    /// Which part to see whole.
    More,
}

/// A question, worked out once: what it asks does not change until it is
/// answered.
struct Asking {
    ask: Ask,
    /// Which of its answers are offered, and for each of all of them the one it
    /// looks like.
    offered: Vec<usize>,
    same: Vec<usize>,
    /// The rows of the tallest one.
    tall: usize,
}

/// A row of the pieces, one by one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    /// One that is in, with its side.
    In(usize, Piece),
    /// The ones of a group that are out: only those of the group one is at are
    /// seen, for there are dozens of them.
    Group(Group),
    Out(Piece),
}

/// A question that was answered.
struct Said {
    step: Step,
    /// The settings before it, to go back.
    before: Config,
    at: usize,
    /// The settings it wrote.
    values: Vec<(String, String)>,
}

/// The widest it is drawn.
const COLUMNS: usize = 100;
/// Before each answer: the bar, its key and the air.
const NUMBER: usize = 4;
/// From here on, two answers fit in a row if they are narrow.
const TWO: usize = 72;
/// The key of each answer. Without the ones that do something else.
const KEYS: &[u8] = b"1234567890abcdefghilmnopstuvwxyz";

const YES: [(&str, [&str; 2]); 2] = [("true", ["Sí", "Yes"]), ("false", ["No", "No"])];

pub struct Steps {
    start: Config,
    draft: Config,
    said: Vec<Said>,
    now: Step,
    asking: Option<Asking>,
    /// The parts with something that was not asked.
    rest: Vec<Part>,
    /// The answer the bar is at, or the row of the pieces.
    at: usize,
    /// The group whose pieces are seen.
    open: Option<Group>,
    /// The parts whose rare things were asked for too.
    detail: Vec<Part>,
    by_hand: bool,
    /// How many questions there are with what has been answered.
    count: usize,
    known: Known,
    nosbar: Accent,
    system: Mode,
    depth: Depth,
    canvas: Canvas,
}

/// The rows of a step: the ones that move, and which of them have to be seen.
#[derive(Default)]
struct Sheet {
    head: Vec<String>,
    rows: Vec<String>,
    here: std::ops::Range<usize>,
}

/// An answer as it is drawn, ready to be put beside another.
struct Offer {
    title: String,
    rows: Vec<String>,
}

impl Steps {
    pub fn new(
        editor: &Editor,
        store: &Store,
        known: Known,
        system: Mode,
        depth: Depth,
        canvas: Canvas,
    ) -> Self {
        let mut start = editor.config().clone();
        if known.ascii && start.prompt.charset == Charset::Auto {
            start.prompt.charset = Charset::Ascii;
        }
        let mut steps = Self {
            draft: start.clone(),
            start,
            said: Vec::new(),
            now: Step::End,
            asking: None,
            rest: Vec::new(),
            at: 0,
            open: None,
            detail: Vec::new(),
            by_hand: false,
            count: 0,
            known,
            nosbar: editor.nosbar(store),
            system,
            depth,
            canvas,
        };
        steps.go_on();
        steps
    }

    /// Writes what was chosen, and only that.
    pub fn write(&self, editor: &mut Editor) -> bool {
        let ascii = self.known.ascii.then_some(self.start.prompt.charset);
        let (start, draft) = (&self.start.prompt, &self.draft.prompt);
        let moved = (&start.lists, &start.pieces) != (&draft.lists, &draft.pieces);
        editor.choose(|config| {
            if let Some(charset) = ascii {
                config.prompt.charset = charset;
            }
            for (key, value) in self.said.iter().flat_map(|s| &s.values) {
                if let Ok(new) = describe::set(config, key, value) {
                    *config = new;
                }
            }
            if moved {
                config.prompt.lists = draft.lists.clone();
                config.prompt.pieces.clone_from(&draft.pieces);
            }
        });
        editor.trouble().is_none()
    }

    // ------------------------------------------------------------ the way

    /// Every question there is with the settings as they are now.
    fn plan(&self) -> Vec<Step> {
        let preview = self.preview(80);
        let mut plan = Vec::new();
        for part in menu::asked() {
            if part == Part::Pieces {
                plan.push(Step::Arrange);
                if self.by_hand {
                    plan.push(Step::Lists);
                }
                continue;
            }
            if part == Part::Tools && describe::aliases().next().is_some() {
                plan.push(Step::Aliases);
            }
            let asks = self.first(&preview, part, self.detail.contains(&part));
            plan.extend(asks.map(|a| Step::Ask(a.key)));
        }
        plan.push(Step::End);
        plan
    }

    /// What there is to ask of a part, the rare too or not. The tools are not of
    /// the prompt: they are asked only by who wants to see them.
    fn first(&self, preview: &Preview, part: Part, whole: bool) -> impl Iterator<Item = Ask> {
        let some = part != Part::Tools;
        let mut asks = menu::asks(&self.draft, part);
        asks.retain(|a| !self.is_known(&a.key) && (whole || some && a.first));
        preview.worth(asks).into_iter()
    }

    /// The parts with something that was not asked.
    fn more(&self) -> Vec<Part> {
        let preview = self.preview(80);
        let all = menu::asked().filter(|p| *p != Part::Pieces && !self.detail.contains(p));
        all.filter(|part| {
            self.first(&preview, *part, true).count() > self.first(&preview, *part, false).count()
        })
        .collect()
    }

    fn is_known(&self, key: &str) -> bool {
        match key {
            "charset" => self.known.font || self.known.ascii,
            "theme" => self.known.background,
            _ => false,
        }
    }

    /// To the first question that has no answer yet.
    fn go_on(&mut self) {
        let plan = self.plan();
        let answered = |step: &Step| self.said.iter().any(|s| s.step == *step);
        // Which part to see is not one of the questions.
        self.count = self.said.len() + plan.iter().filter(|s| !answered(s)).count();
        let next = plan.into_iter().find(|s| !answered(s));
        self.enter(next.unwrap_or(Step::End));
        self.at = self.current();
    }

    /// Works out what the step needs to be drawn.
    fn enter(&mut self, step: Step) {
        self.now = step;
        self.asking = match &self.now {
            Step::Ask(key) => self.ask(key).map(|ask| {
                let (offered, same) = self.offered(&ask);
                let tall = self.preview(100).enough(&ask);
                Asking {
                    ask,
                    offered,
                    same,
                    tall,
                }
            }),
            _ => None,
        };
        self.open = None;
        self.rest = match self.now {
            Step::End | Step::More => self.more(),
            _ => Vec::new(),
        };
    }

    /// The answer the settings already have.
    fn current(&self) -> usize {
        match &self.now {
            Step::Ask(_) => {
                let Some(asking) = &self.asking else { return 0 };
                let now = asking.ask.now.map(|now| asking.same[now]);
                // Written by hand, it is none of them, and Enter leaves it.
                let at = asking.offered.iter().position(|n| Some(*n) == now);
                at.unwrap_or(asking.offered.len())
            }
            Step::Arrange => ARRANGEMENTS
                .iter()
                .position(|a| a.is(&self.draft))
                .unwrap_or(ARRANGEMENTS.len()),
            // Some of them and not others: Enter leaves it as it is.
            Step::Aliases => self.aliases().map_or(YES.len(), |on| usize::from(!on)),
            _ => 0,
        }
    }

    /// Whether the aliases are on; nothing, when only some are.
    fn aliases(&self) -> Option<bool> {
        let of = |s: &describe::Setting| describe::get(&self.draft, s.key);
        let mut all = describe::aliases().map(|s| of(s).as_deref() == Some("true"));
        let first = all.next()?;
        all.all(|on| on == first).then_some(first)
    }

    fn ask(&self, key: &str) -> Option<Ask> {
        let all = menu::asked().filter(|p| *p != Part::Pieces);
        let mut asks = all.flat_map(|part| menu::asks(&self.draft, part));
        let ask = asks.find(|a| a.key == *key)?;
        self.preview(80).worth(vec![ask]).pop()
    }

    /// The answers that are seen different from the ones before them, and for
    /// each one the one it looks like.
    fn offered(&self, ask: &Ask) -> (Vec<usize>, Vec<usize>) {
        let count = ask.answers().len();
        // What is told by its colors or its name is more than what is drawn: a
        // theme that follows the terminal is not the dark one.
        if matches!(ask.shown, Shown::Name | Shown::Hue(_) | Shown::Swatch) {
            return ((0..count).collect(), (0..count).collect());
        }
        let preview = self.preview(80);
        let drawn: Vec<_> = (0..count).map(|at| preview.answer(ask, at)).collect();
        let same: Vec<usize> = (0..count)
            .map(|at| drawn.iter().position(|d| *d == drawn[at]).unwrap_or(at))
            .collect();
        let offered = (0..count).filter(|at| same[*at] == *at).collect();
        (offered, same)
    }

    // ------------------------------------------------------------ keys

    pub fn press(&mut self, key: Key) -> Next {
        match key {
            Key::Quit | Key::Letter('q') => return Next::Left,
            Key::Letter('r') => {
                self.draft = self.start.clone();
                self.said.clear();
                self.detail.clear();
                self.by_hand = false;
                self.go_on();
            }
            Key::Back if self.now == Step::More => self.go_on(),
            Key::Back => {
                let Some(last) = self.said.pop() else {
                    return Next::Left;
                };
                self.draft = last.before;
                self.enter(last.step);
                self.at = last.at;
                match self.now {
                    Step::Arrange => self.by_hand = false,
                    // To the end: which part it was is not a question.
                    Step::More => {
                        self.detail.pop();
                        self.go_on();
                    }
                    _ => {}
                }
            }
            Key::Letter('+') if self.now == Step::End && !self.rest.is_empty() => {
                self.enter(Step::More);
                self.at = 0;
            }
            Key::Enter if self.now == Step::End => return Next::Done,
            Key::Enter => self.answer(self.at),
            Key::Letter(c) if self.now != Step::Lists => {
                let at = KEYS.iter().position(|k| char::from(*k) == c);
                if let Some(at) = at.filter(|at| *at < self.answers()) {
                    self.answer(at);
                }
            }
            _ if self.now == Step::Lists => self.press_piece(key),
            _ => self.at = among(self.answers(), self.at, self.per_row(COLUMNS), key),
        }
        Next::Stay
    }

    fn answers(&self) -> usize {
        match &self.now {
            Step::Ask(_) => self.asking.as_ref().map_or(0, |a| a.offered.len()),
            Step::Arrange => ARRANGEMENTS.len() + 1,
            Step::Lists => self.pieces().len(),
            Step::More => self.rest.len(),
            Step::Aliases => YES.len(),
            Step::End => 0,
        }
    }

    fn answer(&mut self, at: usize) {
        let before = self.draft.clone();
        let mut values = Vec::new();
        match self.now.clone() {
            Step::Ask(key) => {
                let Some(asking) = &self.asking else { return };
                let ask = &asking.ask;
                // One that looks the same as what there was changes nothing.
                let now = ask.now.map(|now| asking.same[now]);
                if let Some(at) = asking
                    .offered
                    .get(at)
                    .copied()
                    .filter(|at| now != Some(*at))
                {
                    let text = ask.answers()[at].value.clone();
                    self.draft = ask.answer(&self.draft, at);
                    values.extend(text.map(|text| (key, text)));
                }
            }
            Step::Arrange => match ARRANGEMENTS.get(at) {
                Some(ready) if !ready.is(&self.draft) => ready.take(&mut self.draft),
                Some(_) => {}
                None => self.by_hand = true,
            },
            Step::More => match self.rest.get(at) {
                Some(part) => self.detail.push(*part),
                None => return,
            },
            Step::Aliases if at < YES.len() && self.aliases() != Some(at == 0) => {
                for alias in describe::aliases() {
                    if let Ok(new) = describe::set(&self.draft, alias.key, YES[at].0) {
                        self.draft = new;
                        values.push((alias.key.to_owned(), YES[at].0.to_owned()));
                    }
                }
            }
            Step::Aliases | Step::Lists | Step::End => {}
        }
        self.said.push(Said {
            step: self.now.clone(),
            before,
            at,
            values,
        });
        self.go_on();
    }

    /// The rows of the pieces: those of each side, and the groups of the ones
    /// that are out.
    fn pieces(&self) -> Vec<Row> {
        let mut all = Vec::new();
        for (n, side) in menu::sides(&self.draft).into_iter().enumerate() {
            all.extend(side.into_iter().map(|p| Row::In(n, p)));
        }
        for (group, _) in menu::groups() {
            let out = menu::spare(&self.draft, Some(group), "");
            if out.is_empty() {
                continue;
            }
            all.push(Row::Group(group));
            if self.open == Some(group) {
                all.extend(out.into_iter().map(Row::Out));
            }
        }
        all
    }

    /// Puts the bar at a row; at a group, it opens.
    fn go(&mut self, row: Row) {
        if let Row::Group(group) = row {
            self.open = Some(group);
        }
        let now = self.pieces().iter().position(|r| *r == row);
        self.at = now.unwrap_or(self.at);
    }

    fn press_piece(&mut self, key: Key) {
        let all = self.pieces();
        let Some(row) = all.get(self.at).copied() else {
            return;
        };
        let is_group = |row: &&Row| matches!(row, Row::Group(_));
        match (key, row) {
            (Key::Up | Key::Down, _) => {
                self.go(all[among(all.len(), self.at, 1, key)]);
                return;
            }
            // From group to group.
            (Key::Right, Row::Group(_) | Row::Out(_)) => {
                if let Some(next) = all[self.at + 1..].iter().find(is_group) {
                    self.go(*next);
                }
                return;
            }
            (Key::Left, Row::Group(_) | Row::Out(_)) => {
                if let Some(last) = all[..self.at].iter().rfind(is_group) {
                    self.go(*last);
                }
                return;
            }
            _ => {}
        }
        let sides = menu::sides(&self.draft);
        let count = menu::has_sides(&self.draft);
        let (piece, to) = match row {
            Row::Group(_) => return,
            Row::Out(piece) if key == Key::Space => (piece, Some(menu::home(&self.draft, piece))),
            Row::Out(_) => return,
            Row::In(s, piece) => {
                let at = sides[s].iter().position(|p| *p == piece).unwrap_or(0);
                let to = match key {
                    Key::Space => None,
                    // Through the end of a side, to the next one.
                    Key::Raise if at > 0 => Some((s, at - 1)),
                    Key::Raise if s > 0 => Some((s - 1, usize::MAX)),
                    Key::Lower if at + 1 < sides[s].len() => Some((s, at + 1)),
                    Key::Lower if s + 1 < count => Some((s + 1, 0)),
                    Key::Left if s > 0 => Some((s - 1, at)),
                    Key::Right if s + 1 < count => Some((s + 1, at)),
                    _ => return,
                };
                (piece, to)
            }
        };
        self.draft = menu::put(&self.draft, piece, to);
        let all = self.pieces();
        // The bar goes with it.
        let now = |r: &Row| matches!(r, Row::In(_, p) if *p == piece);
        let now = all.iter().position(now);
        self.at = now.unwrap_or(self.at).min(all.len().saturating_sub(1));
        if let Some(Row::Group(group)) = all.get(self.at) {
            self.open = Some(*group);
        }
    }

    // ------------------------------------------------------------ drawing

    /// The rows of the step, no more than fit.
    pub fn rows(&self, columns: usize, rows: usize) -> Vec<String> {
        let columns = columns.min(COLUMNS);
        let preview = self.preview(columns);
        let pen = Pen {
            preview: &preview,
            letters: self.letters(),
        };
        let mut sheet = Sheet {
            head: vec![self.progress(&pen, columns), String::new()],
            ..Sheet::default()
        };
        let say = |text| pen.plain(in_ours(text));
        let title = match &self.now {
            Step::Ask(key) => {
                let question = QUESTIONS.iter().find(|q| q.0 == key.as_str());
                let name = self.asking.as_ref().map_or("", |a| a.ask.title);
                question.map_or_else(|| pen.plain(name), |q| say(q.1))
            }
            Step::Arrange | Step::Lists => pen.plain(menu::part_title(Part::Pieces)),
            Step::End => say(["Así queda", "How it is left"]),
            Step::More => say(["Más", "More"]),
            Step::Aliases => {
                let names = describe::aliases().map(|a| in_ours(a.title));
                format!("Alias  {}", names.collect::<Vec<_>>().join(" "))
            }
        };
        sheet
            .head
            .push(format!("  {}", pen.bold(&title, Token::Text)));
        sheet.head.push(String::new());
        match &self.now {
            Step::Ask(_) => {
                if let Some(asking) = &self.asking {
                    self.draw_ask(&pen, &mut sheet, asking, columns, rows);
                }
            }
            Step::Arrange => self.draw_arrange(&pen, &mut sheet, columns, rows),
            Step::Lists => self.draw_lists(&pen, &mut sheet, columns),
            Step::Aliases => {
                let inside = preview.wide(columns.saturating_sub(NUMBER + 1));
                let offer = |(value, name): &(&str, [&'static str; 2])| Offer {
                    title: pen.plain(in_ours(*name)),
                    rows: inside.everyday(*value == "true"),
                };
                let both: Vec<Offer> = YES.iter().map(offer).collect();
                self.place(&pen, &mut sheet, &both, 1, columns, rows);
            }
            Step::More => {
                let parts = self.rest.iter().map(|part| Offer {
                    title: pen.plain(menu::part_title(*part)),
                    rows: Vec::new(),
                });
                let parts: Vec<Offer> = parts.collect();
                self.place(&pen, &mut sheet, &parts, 1, columns, rows);
            }
            Step::End => {
                let inside = preview.wide(columns.saturating_sub(2));
                let mut blocks = inside.history();
                blocks.push(inside.failed("nmap -sV $TARGET"));
                let air = inside.config.prompt.spacing;
                for block in blocks {
                    sheet
                        .rows
                        .extend(block.into_iter().map(|r| format!("  {r}")));
                    if air {
                        sheet.rows.push(String::new());
                    }
                }
            }
        }
        cut(sheet, self.keys(&pen, columns), rows)
    }

    /// With the settings as they would be, in so many columns.
    fn preview(&self, columns: usize) -> Preview {
        let mut config = self.draft.clone();
        if config.look.accent == Accent::Nosbar {
            config.look.accent = self.nosbar;
        }
        let canvas = Canvas {
            columns,
            ..self.canvas
        };
        Preview::new(&config, self.system, self.depth, canvas)
    }

    /// The signs around the drawings: only the ones that are known to be seen.
    fn letters(&self) -> Letters {
        let asking = self.now == Step::Ask("charset".to_owned());
        match self.draft.prompt.charset {
            Charset::Ascii => Letters::Ascii,
            _ if !self.canvas.pictures => Letters::Ascii,
            Charset::Unicode => Letters::Unicode,
            _ if asking => Letters::Unicode,
            Charset::Nerd2 => Letters::Unicode,
            Charset::Auto | Charset::Nerd => Letters::Nerd,
        }
    }

    /// The ghost eats a dot at each step.
    fn progress(&self, pen: &Pen<'_>, columns: usize) -> String {
        // With more questions than room, each dot is a few of them.
        let most = (columns.saturating_sub(4) / 2).clamp(1, 30);
        let count = self.count.min(most);
        let at = self.said.len() * count / self.count.max(1);
        let dot = format!("{} ", pen.ink(pen.sign("•", "•", "."), Token::Dim));
        format!(
            "  {}{}{}",
            "  ".repeat(at),
            pen.ink(pen.sign("\u{f165d} ", "> ", "> "), Token::Accent),
            dot.repeat(count.saturating_sub(at + 1))
        )
    }

    fn keys(&self, pen: &Pen<'_>, columns: usize) -> String {
        let count = self.answers().min(KEYS.len());
        let all = match count {
            0 => String::new(),
            count => {
                let last = char::from(KEYS[count - 1]);
                if count == 11 {
                    "1-0 a".to_owned()
                } else if count > 10 {
                    format!("1-0 a-{last}")
                } else {
                    format!("1-{last}")
                }
            }
        };
        let arrows = pen.sign("↑↓", "↑↓", "^v").to_owned();
        let mut keys: Vec<(String, [&'static str; 2])> = match self.now {
            Step::End => {
                let mut keys = vec![("enter".to_owned(), ["guardar", "save"])];
                if !self.rest.is_empty() {
                    keys.push(("+".to_owned(), ["más", "more"]));
                }
                keys
            }
            Step::Lists => vec![
                (pen.sign("←↑↓→", "←↑↓→", "<^v>").to_owned(), ["", ""]),
                (
                    in_ours(["espacio", "space"]).to_owned(),
                    ["pone o quita", "in or out"],
                ),
                (format!("shift {arrows}"), ["mueve", "moves"]),
                ("enter".to_owned(), ["sigue", "next"]),
            ],
            _ => vec![(all, ["", ""]), (format!("{arrows} enter"), ["", ""])],
        };
        // Where there are others to say, these have been seen in every step.
        let same: [(&str, [&'static str; 2]); 3] = [
            ("esc", ["atrás", "back"]),
            ("r", ["de nuevo", "restart"]),
            ("q", ["salir", "quit"]),
        ];
        let known = self.now == Step::Lists;
        keys.extend(same.map(|(key, does)| (key.to_owned(), if known { ["", ""] } else { does })));
        let long = |with: bool| {
            let each = keys.iter().map(|(key, does)| {
                let does = pen.plain(in_ours(*does));
                if does.is_empty() || !with {
                    (key.clone(), String::new())
                } else {
                    (key.clone(), format!(" {does}"))
                }
            });
            each.collect::<Vec<_>>()
        };
        let size = |all: &[(String, String)]| {
            all.iter()
                .map(|k| width(&k.0) + width(&k.1) + 3)
                .sum::<usize>()
        };
        // In little room, only the keys.
        let mut row = long(true);
        if size(&row) > columns {
            row = long(false);
        }
        let row: Vec<String> = row
            .iter()
            .map(|(key, does)| {
                format!("{}{}", pen.ink(key, Token::Soft), pen.ink(does, Token::Dim))
            })
            .collect();
        format!("  {}", row.join("   "))
    }

    /// How many answers go in a row.
    fn per_row(&self, columns: usize) -> usize {
        let Some(Asking { ask, .. }) = &self.asking else {
            return 1;
        };
        let wide = columns.min(COLUMNS) >= TWO;
        match ask.shown {
            Shown::Hue(_) if wide => 4,
            Shown::Hue(_) => 2,
            Shown::Past if wide => 2,
            Shown::Look | Shown::Sign if wide && ask.answers().len() > 6 => 2,
            _ => 1,
        }
    }

    fn draw_ask(
        &self,
        pen: &Pen<'_>,
        sheet: &mut Sheet,
        asking: &Asking,
        columns: usize,
        rows: usize,
    ) {
        let each = self.per_row(columns);
        let room = columns / each;
        let inside = room.saturating_sub(NUMBER + 1);
        let Asking {
            ask,
            offered,
            same,
            tall,
        } = asking;
        let options = offered.iter().map(|at| {
            let at = *at;
            // Of the ones that look the same, the last says best what it is:
            // the font, and not that nosh guesses it.
            let name = same.iter().rposition(|s| *s == at).unwrap_or(at);
            let title = pen.plain(&ask.answers()[name].title);
            let new = ask.answer(&self.draft, at);
            let preview = self.resolved(&new, inside);
            match ask.shown {
                Shown::Hue(token) => {
                    let sign = pen.sign("\u{f165d} ", "● ", "# ");
                    Offer {
                        title: format!("{} {title}", preview.ink(sign, token, false)),
                        rows: Vec::new(),
                    }
                }
                Shown::Swatch => {
                    let dot = pen.sign("●", "●", "#");
                    let colors: Vec<String> = nosh_preview::COLORS
                        .iter()
                        .map(|token| preview.ink(dot, *token, false))
                        .collect();
                    let line = preview.shown(Shown::Line).concat();
                    Offer {
                        title,
                        rows: vec![format!("{}   {line}", colors.join(" "))],
                    }
                }
                _ => Offer {
                    title,
                    rows: self.preview(inside).fitted(ask, at, *tall),
                },
            }
        });
        let options: Vec<Offer> = options.collect();
        self.place(pen, sheet, &options, each, room, rows);
        if matches!(ask.shown, Shown::Hue(_)) {
            // All of it, as it is with the one the bar is at.
            let at = offered.get(self.at).copied();
            let new = at.map_or_else(|| self.draft.clone(), |at| ask.answer(&self.draft, at));
            let preview = self.resolved(&new, columns.saturating_sub(4));
            for block in [
                preview.failed("nmap -sV $TARGET"),
                preview.shown(Shown::Line),
            ] {
                sheet.rows.push(String::new());
                sheet
                    .rows
                    .extend(block.into_iter().map(|r| format!("  {r}")));
            }
        }
    }

    fn resolved(&self, config: &Config, columns: usize) -> Preview {
        let mut config = config.clone();
        if config.look.accent == Accent::Nosbar {
            config.look.accent = self.nosbar;
        }
        self.preview(columns).of(&config)
    }

    fn draw_arrange(&self, pen: &Pen<'_>, sheet: &mut Sheet, columns: usize, rows: usize) {
        let inside = columns.saturating_sub(NUMBER + 1);
        let mut options: Vec<Offer> = ARRANGEMENTS
            .iter()
            .map(|ready| {
                let mut new = self.draft.clone();
                ready.take(&mut new);
                Offer {
                    title: pen.plain(in_ours(ready.title)),
                    rows: self.resolved(&new, inside).busy(),
                }
            })
            .collect();
        let own = !ARRANGEMENTS.iter().any(|a| a.is(&self.draft));
        options.push(Offer {
            title: pen.plain(in_ours(["Una por una", "One by one"])),
            // What there is, when it is none of the others.
            rows: if own {
                self.resolved(&self.draft, inside).busy()
            } else {
                Vec::new()
            },
        });
        self.place(pen, sheet, &options, 1, columns, rows);
    }

    /// The answers with their keys, so many in a row.
    fn place(
        &self,
        pen: &Pen<'_>,
        sheet: &mut Sheet,
        options: &[Offer],
        each: usize,
        room: usize,
        most: usize,
    ) {
        let tall = |row: &[Offer]| row.iter().map(|o| o.rows.len() + 1).max().unwrap_or(0);
        let all: usize = options.chunks(each).map(tall).sum();
        let lines = options.chunks(each).count();
        // The air between them, only if there is room for it and it is needed.
        let some = options.iter().any(|o| !o.rows.is_empty());
        let air = some && all + lines + sheet.head.len() < most;
        for (line, row) in options.chunks(each).enumerate() {
            let start = sheet.rows.len();
            for down in 0..tall(row) {
                let mut out = String::new();
                for (n, option) in row.iter().enumerate() {
                    let at = line * each + n;
                    let here = at == self.at;
                    let text = if down == 0 {
                        let key = char::from(KEYS.get(at).copied().unwrap_or(b' '));
                        let ink = if here { Token::Accent } else { Token::Soft };
                        let title = if here {
                            pen.bold(&option.title, Token::Text)
                        } else {
                            pen.ink(&option.title, Token::Soft)
                        };
                        format!(
                            "{} {}  {title}",
                            pen.bar(here),
                            pen.bold(&key.to_string(), ink)
                        )
                    } else {
                        let row = option.rows.get(down - 1).cloned().unwrap_or_default();
                        let there = here && down <= option.rows.len();
                        format!("{}    {row}", pen.bar(there))
                    };
                    let used = width(&strip(&text));
                    out.push_str(&text);
                    if n + 1 < row.len() {
                        out.push_str(&" ".repeat(room.saturating_sub(used)));
                    }
                }
                sheet.rows.push(out);
            }
            if (line * each..line * each + row.len()).contains(&self.at) {
                sheet.here = start..sheet.rows.len();
            }
            if air && line + 1 < lines {
                sheet.rows.push(String::new());
            }
        }
    }

    fn draw_lists(&self, pen: &Pen<'_>, sheet: &mut Sheet, columns: usize) {
        let inside = pen.preview.wide(columns.saturating_sub(4));
        let sample = inside.busy().into_iter().map(|r| format!("  {r}"));
        sheet.head.extend(sample);
        sheet.head.push(String::new());
        let all = self.pieces();
        let head = |sheet: &mut Sheet, name: [&'static str; 2]| {
            let name = pen.plain(in_ours(name));
            sheet.rows.push(format!("  {}", pen.ink(&name, Token::Dim)));
        };
        let mut side = 0;
        let sides = menu::has_sides(&self.draft);
        for (at, row) in all.iter().enumerate() {
            let here = at == self.at;
            // The names of the sides, also of the ones with nothing.
            let until = match row {
                Row::In(s, _) => s + 1,
                _ => sides,
            };
            let first = sheet.rows.len();
            let new = side < until;
            for (_, name) in &SIDES[side.min(until)..until] {
                head(sheet, *name);
            }
            side = side.max(until);
            if at > 0 && matches!(row, Row::Group(_)) && matches!(all[at - 1], Row::In(..)) {
                head(sheet, ["Fuera", "Out"]);
            }
            let ink = |text: &str, token| {
                if here {
                    pen.bold(text, Token::Text)
                } else {
                    pen.ink(text, token)
                }
            };
            let text = match row {
                Row::In(_, piece) => {
                    let name = format!("{:<14}", pen.plain(title(*piece)));
                    ink(&name, Token::Text) + &pen.preview.piece(*piece)
                }
                Row::Out(piece) => {
                    let name = format!("  {:<22} ", pen.plain(title(*piece)));
                    ink(&name, Token::Soft) + &pen.preview.piece(*piece)
                }
                Row::Group(group) => {
                    let name = menu::groups().find(|g| g.0 == *group).map_or("", |g| g.1);
                    let count = menu::spare(&self.draft, Some(*group), "").len().to_string();
                    let name = format!("{:<14}", pen.plain(name));
                    ink(&name, Token::Text) + &pen.ink(&count, Token::Dim)
                }
            };
            let start = sheet.rows.len();
            sheet.rows.push(format!("{}   {text}", pen.bar(here)));
            if here {
                // With the name of its side, if it is the first, and with some
                // of what a group has.
                let more = if matches!(row, Row::Group(_)) { 5 } else { 1 };
                let from = if new { first } else { start };
                sheet.here = from..start + more;
            }
        }
        sheet.here.end = sheet.here.end.min(sheet.rows.len());
    }
}

/// Where a key takes from `at`, among `count` in rows of `each`.
fn among(count: usize, at: usize, each: usize, key: Key) -> usize {
    let last = count.saturating_sub(1);
    match key {
        Key::Left => at.saturating_sub(1),
        Key::Right => (at + 1).min(last),
        Key::Up if at >= each => at - each,
        Key::Down if at + each <= last => at + each,
        Key::Down if at / each < last / each => last,
        _ => at,
    }
}

/// The title and the keys are always there; in a terminal that is too short,
/// between them the part where one is.
fn cut(sheet: Sheet, keys: String, most: usize) -> Vec<String> {
    let Sheet {
        mut head,
        rows,
        here,
    } = sheet;
    // What is over the answers goes before they do.
    while head.len() + 4 > most && head.len() > 1 {
        head.remove(1);
    }
    let room = most.saturating_sub(head.len() + 2);
    let mut all = head;
    if rows.len() <= room {
        all.extend(rows);
        all.push(String::new());
    } else {
        let room = most.saturating_sub(all.len() + 1).max(1);
        // As little as is needed, and never past the end.
        let from = if here.end <= room {
            0
        } else {
            (here.end - room).min(here.start)
        };
        let from = from.min(rows.len().saturating_sub(room));
        all.extend(rows.into_iter().skip(from).take(room));
    }
    all.push(keys);
    // The last ones are where one is.
    let extra = all.len().saturating_sub(most);
    all.drain(..extra);
    all
}

/// Without the escape sequences.
fn strip(ansi: &str) -> String {
    let mut parts = ansi.split('\x1b');
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |all, part| {
        all + part.split_once('m').map_or("", |p| p.1)
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Letters {
    Nerd,
    Unicode,
    Ascii,
}

struct Pen<'a> {
    preview: &'a Preview,
    letters: Letters,
}

impl Pen<'_> {
    fn ink(&self, text: &str, token: Token) -> String {
        self.preview.ink(text, token, false)
    }

    fn bold(&self, text: &str, token: Token) -> String {
        self.preview.ink(text, token, true)
    }

    fn sign<'t>(&self, nerd: &'t str, unicode: &'t str, ascii: &'t str) -> &'t str {
        match self.letters {
            Letters::Nerd => nerd,
            Letters::Unicode => unicode,
            Letters::Ascii => ascii,
        }
    }

    /// Without accents where there are only the letters of ASCII.
    fn plain(&self, text: &str) -> String {
        if self.letters != Letters::Ascii {
            return text.to_owned();
        }
        let letter = |c: char| match c {
            'á' | 'Á' => Some(if c == 'á' { 'a' } else { 'A' }),
            'é' => Some('e'),
            'í' => Some('i'),
            'Í' => Some('I'),
            'ó' => Some('o'),
            'ú' => Some('u'),
            'ñ' => Some('n'),
            c => c.is_ascii().then_some(c),
        };
        text.chars().filter_map(letter).collect()
    }

    fn bar(&self, here: bool) -> String {
        if here {
            self.ink(self.sign("▌", "▌", "|"), Token::Accent)
        } else {
            " ".to_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nosh_config::File;
    use nosh_config::section::Layout;
    use std::path::PathBuf;

    const ALL: Known = Known {
        background: true,
        font: true,
        ascii: false,
    };

    fn start(name: &str, text: &str, known: Known) -> (Editor, Steps) {
        let dir = std::env::temp_dir().join(format!("nosh-wizard-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, text).unwrap();
        let editor = Editor::new(File::open(&path).unwrap());
        let store = Store::new(Some(path));
        let canvas = Canvas::default();
        let steps = Steps::new(&editor, &store, known, Mode::Dark, Depth::True, canvas);
        (editor, steps)
    }

    fn end(editor: &Editor) -> String {
        let path = PathBuf::from(editor.path());
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
        text
    }

    /// Goes on until a question, taking what there is.
    fn until(steps: &mut Steps, key: &str) {
        let want = Step::Ask(key.to_owned());
        for _ in 0..40 {
            if steps.now == want {
                return;
            }
            assert_eq!(steps.press(Key::Enter), Next::Stay, "{key} is not asked");
        }
        panic!("{key} is not asked");
    }

    fn screen(steps: &Steps, columns: usize, rows: usize) -> String {
        strip(&steps.rows(columns, rows).join("\n"))
    }

    #[test]
    fn it_writes_what_was_chosen_and_nothing_else() {
        let (mut editor, mut steps) = start("write", "# Mine.\nmark = \"logo\"\n", ALL);
        assert_eq!(steps.now, Step::Ask("layout".to_owned()));
        steps.press(Key::Letter('3'));
        assert_eq!(steps.draft.prompt.layout, Layout::Above);
        until(&mut steps, "accent");
        steps.press(Key::Letter('4'));
        until(&mut steps, "past");
        let text = screen(&steps, 40, 40);
        assert!(text.contains("2  Punto"), "{text}");
        steps.press(Key::Letter('2'));
        while steps.now != Step::End {
            steps.press(Key::Enter);
        }
        assert_eq!(steps.press(Key::Enter), Next::Done);
        assert!(steps.write(&mut editor));
        let want = "\
# Mine.
mark = \"logo\"
accent = \"blue\"
layout = \"above\"
past = \"dot\"
";
        assert_eq!(end(&editor), want);
    }

    #[test]
    fn to_say_yes_to_all_writes_nothing() {
        let text = "accent = \"#ff8800\"\nleft = [\"dir\"]\n";
        let (mut editor, mut steps) = start("same", text, Known::default());
        for _ in 0..40 {
            if steps.press(Key::Enter) == Next::Done {
                break;
            }
        }
        assert!(steps.write(&mut editor));
        assert_eq!(steps.draft, *editor.config());
        assert_eq!(end(&editor), text);
    }

    #[test]
    fn one_can_go_back_start_again_and_leave() {
        let (editor, mut steps) = start("leave", "", ALL);
        assert_eq!(steps.press(Key::Letter('2')), Next::Stay);
        assert_eq!(steps.draft.prompt.layout, Layout::Side);
        assert_eq!(steps.press(Key::Back), Next::Stay);
        assert_eq!(steps.draft.prompt.layout, Layout::Classic);
        assert_eq!(steps.at, 1, "where one was");
        steps.press(Key::Letter('5'));
        steps.press(Key::Letter('2'));
        assert_eq!(steps.press(Key::Letter('r')), Next::Stay);
        assert_eq!((&steps.draft, steps.said.len()), (&steps.start, 0));
        // A key of no answer, however many looks there are.
        assert!(steps.answers() < KEYS.len());
        steps.press(Key::Letter('z'));
        assert_eq!(steps.said.len(), 0);
        assert_eq!(steps.press(Key::Back), Next::Left);
        assert_eq!(steps.press(Key::Letter('q')), Next::Left);
        assert_eq!(steps.press(Key::Quit), Next::Left);
        assert_eq!(end(&editor), "");
    }

    #[test]
    fn what_the_terminal_says_is_not_asked() {
        let has = |steps: &Steps, key: &str| steps.plan().contains(&Step::Ask(key.to_owned()));
        let (editor, steps) = start("known", "", Known::default());
        assert_eq!(steps.now, Step::Ask("charset".to_owned()));
        assert!(has(&steps, "theme"));
        let text = screen(&steps, 80, 24);
        assert!(text.contains("¿Cuál se ve bien?"), "{text}");
        assert!(text.contains("ASCII") && !text.contains("Automática\n\n"));
        end(&editor);
        let (editor, steps) = start("told", "", ALL);
        assert!(!has(&steps, "charset") && !has(&steps, "theme"));
        end(&editor);
        let ascii = Known { ascii: true, ..ALL };
        let (mut editor, steps) = start("ascii", "", ascii);
        assert!(steps.write(&mut editor));
        assert_eq!(end(&editor), "charset = \"ascii\"\n");
    }

    #[test]
    fn what_changes_nothing_is_skipped_and_the_rest_is_a_key_away() {
        let has = |steps: &Steps, key: &str| steps.plan().contains(&Step::Ask(key.to_owned()));
        let (editor, mut steps) = start("detail", "", ALL);
        assert!(!has(&steps, "fill"), "it is rare");
        while steps.now != Step::End {
            steps.press(Key::Enter);
        }
        steps.press(Key::Letter('+'));
        let text = screen(&steps, 80, 24);
        let row = text.lines().find(|l| l.contains("Forma")).unwrap();
        steps.press(Key::Back);
        assert_eq!(steps.now, Step::End);
        steps.press(Key::Letter('+'));
        let key = row.trim_start_matches(['▌', ' ']).chars().next().unwrap();
        steps.press(Key::Letter(key));
        assert!(has(&steps, "fill") && !has(&steps, "ends"));
        until(&mut steps, "fill");
        let fill = steps.ask("fill").unwrap();
        let solid = |n: &usize| fill.answers()[*n].value.as_deref() == Some("solid");
        let at = steps.offered(&fill).0.iter().position(solid);
        steps.press(Key::Letter(char::from(KEYS[at.unwrap()])));
        assert!(has(&steps, "ends"), "now there is something to end");
        // Back out of the detail, and to the end again.
        while steps.now != Step::End {
            steps.press(Key::Back);
        }
        assert!(steps.detail.is_empty());
        let shape = |steps: &Steps| steps.draft.prompt.shape();
        assert_eq!(shape(&steps), steps.start.prompt.shape());
        end(&editor);
    }

    #[test]
    fn the_pieces_go_where_one_says() {
        let (mut editor, mut steps) = start("pieces", "", ALL);
        while steps.now != Step::Arrange {
            steps.press(Key::Enter);
        }
        let text = screen(&steps, 80, 24);
        assert!(text.contains("2  VPN a la izquierda"), "{text}");
        steps.press(Key::Letter('2'));
        assert!(ARRANGEMENTS[1].is(&steps.draft));
        steps.press(Key::Back);
        let last = char::from(KEYS[ARRANGEMENTS.len()]);
        steps.press(Key::Letter(last));
        assert_eq!(steps.now, Step::Lists);
        // Machine, folder, git; result, tunnel, target.
        for _ in 0..4 {
            steps.press(Key::Down);
        }
        steps.press(Key::Left);
        assert_eq!(menu::sides(&steps.draft)[0][1], Piece::Vpn);
        steps.press(Key::Lower);
        let left = [Piece::Machine, Piece::Dir, Piece::Vpn, Piece::Git];
        assert_eq!(menu::sides(&steps.draft)[0], left);
        steps.press(Key::Down);
        steps.press(Key::Space);
        assert!(!steps.draft.prompt.wanted().contains(&Piece::Git));
        // Of the dozens that are out, only the groups, and the pieces of the
        // one that one is at.
        let groups = |steps: &Steps| {
            let all = steps.pieces();
            all.iter().filter(|r| matches!(r, Row::Group(_))).count()
        };
        assert!(groups(&steps) > 4 && steps.pieces().len() < 20);
        while !matches!(steps.pieces()[steps.at], Row::Group(_)) {
            steps.press(Key::Down);
        }
        let first = steps.open;
        steps.press(Key::Down);
        assert!(matches!(steps.pieces()[steps.at], Row::Out(_)));
        steps.press(Key::Right);
        assert!(steps.open.is_some() && steps.open != first);
        let text = screen(&steps, 80, 24);
        assert!(text.contains("Fuera") && text.contains("Pentest"), "{text}");
        assert!(text.contains("espacio pone o quita"), "{text}");
        steps.press(Key::Down);
        let Row::Out(piece) = steps.pieces()[steps.at] else {
            panic!("a piece that is out")
        };
        steps.press(Key::Space);
        assert!(steps.draft.prompt.wanted().contains(&piece));
        assert!(matches!(steps.pieces()[steps.at], Row::In(_, p) if p == piece));
        steps.press(Key::Space);
        assert!(!steps.draft.prompt.wanted().contains(&piece));
        while steps.press(Key::Enter) != Next::Done {}
        assert!(steps.write(&mut editor));
        let text = end(&editor);
        assert!(
            text.contains("left = [\"machine\", \"dir\", \"vpn\"]"),
            "{text}"
        );
    }

    /// They are off, and one answer turns the five of them on.
    #[test]
    fn the_aliases_are_asked_for() {
        let (mut editor, mut steps) = start("aliases", "", ALL);
        let values = |config: &Config| {
            let of = |a: &describe::Setting| describe::get(config, a.key);
            let all: Vec<_> = describe::aliases().map(of).collect();
            all.into_iter().flatten().collect::<Vec<String>>()
        };
        assert_eq!(values(editor.config()), ["false"; 5]);
        while steps.now != Step::Aliases {
            assert_eq!(steps.press(Key::Enter), Next::Stay);
        }
        let text = screen(&steps, 80, 24);
        assert!(text.contains("▌ 2  No"), "no, unless it is said: {text}");
        steps.press(Key::Letter('1'));
        steps.press(Key::Back);
        assert_eq!(values(&steps.draft), ["false"; 5], "gone back");
        steps.press(Key::Letter('1'));
        assert_eq!(steps.aliases(), Some(true));
        while steps.press(Key::Enter) != Next::Done {}
        assert!(steps.write(&mut editor));
        assert_eq!(values(editor.config()), ["true"; 5]);
        let want = "alias-ls = true\nalias-ll = true\nalias-la = true\nalias-lt = true\nalias-cat = true\n";
        assert_eq!(end(&editor), want);
    }

    #[test]
    fn it_fits_in_any_terminal() {
        for (name, text) in [("small", ""), ("small-islands", "layout = \"islands\"\n")] {
            let (editor, mut steps) = start(name, text, Known::default());
            steps.detail = menu::asked().collect();
            loop {
                for (columns, rows) in [(80, 24), (40, 12), (30, 8), (10, 3), (200, 60), (1, 1)] {
                    let all = steps.rows(columns, rows);
                    assert!(all.len() <= rows, "{:?} {columns}x{rows}", steps.now);
                }
                // In the usual size, the answer one is at and the keys.
                for at in 0..steps.answers() {
                    steps.at = at;
                    let text = screen(&steps, 80, 24);
                    assert!(text.contains("esc"), "{text}");
                    if steps.now != Step::Lists {
                        let sign = KEYS.get(at).copied().map_or(' ', char::from);
                        let key = format!("▌ {sign}  ");
                        let ascii = key.replace('▌', "|");
                        assert!(
                            text.contains(&key) || text.contains(&ascii),
                            "{key}: {text}"
                        );
                    }
                    for row in text.lines() {
                        assert!(width(row) <= 80, "{:?}: {row}", steps.now);
                    }
                }
                steps.at = 0;
                if steps.press(Key::Enter) == Next::Done {
                    break;
                }
            }
            end(&editor);
        }
    }

    /// After saying that a font has none, no drawing of a Nerd Font is seen
    /// again; with ASCII, nothing else but its letters around the prompt.
    #[test]
    fn without_a_nerd_font_there_are_none_of_its_drawings() {
        for (name, value) in [("unicode", "unicode"), ("plain", "ascii")] {
            let (editor, mut steps) = start(name, "", Known::default());
            let ask = steps.ask("charset").unwrap();
            let offered = steps.offered(&ask).0;
            let at = offered
                .iter()
                .position(|n| ask.answers()[*n].value.as_deref() == Some(value));
            steps.press(Key::Letter(char::from(KEYS[at.unwrap()])));
            loop {
                let text = screen(&steps, 80, 24);
                let private = |c: char| matches!(c, '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..);
                assert!(!text.contains(private), "{:?}: {text}", steps.now);
                if value == "ascii" {
                    let title = steps.rows(80, 24)[2].clone();
                    assert!(title.is_ascii(), "{title}");
                }
                if steps.press(Key::Enter) == Next::Done {
                    break;
                }
            }
            end(&editor);
        }
    }
}
