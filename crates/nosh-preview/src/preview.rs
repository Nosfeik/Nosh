//! A piece of terminal, as text with escape sequences.

use crate::menu::{Ask, What};
use crate::scenes;
use crate::world::{MadeUp, Options};
use nosh_config::describe::{Part, Shown};
use nosh_config::section::piece::Lists;
use nosh_config::section::shape::{Icons, Keep, Rows};
use nosh_config::section::{Commands, Layout, Piece};
use nosh_config::{Color, Config, Depth, Mode, Palette, Style, Theme, Token};
use nosh_prompt::draw::Place;
use nosh_prompt::{Canvas, Facts, draw};

/// The rows of one prompt. What does not fit in the window is left out by
/// whole blocks, never half a prompt.
pub type Block = Vec<String>;

pub struct Preview {
    pub config: Config,
    pub theme: Theme,
    pub canvas: Canvas,
    /// The theme of who has not asked for one, and the colors there are.
    system: Mode,
    depth: Depth,
}

/// What a palette is told by.
pub const COLORS: [Token; 8] = [
    Token::Accent,
    Token::Mine,
    Token::Command,
    Token::Option,
    Token::String,
    Token::Path,
    Token::Change,
    Token::Error,
];

impl Preview {
    /// `system` is the theme for who has not asked for one.
    pub fn new(config: &Config, system: Mode, depth: Depth, canvas: Canvas) -> Self {
        Self {
            config: config.clone(),
            theme: Theme::new(config, system, depth),
            canvas,
            system,
            depth,
        }
    }

    /// The same with other settings.
    pub fn with(&self, change: impl FnOnce(&mut Config)) -> Self {
        let mut config = self.config.clone();
        change(&mut config);
        self.of(&config)
    }

    /// The same with these settings.
    pub fn of(&self, config: &Config) -> Self {
        Self::new(config, self.system, self.depth, self.canvas)
    }

    /// The same in another width.
    pub fn wide(&self, columns: usize) -> Self {
        let mut other = self.of(&self.config);
        other.canvas.columns = columns;
        other
    }

    /// A command with its colors.
    pub fn line(&self, command: &str) -> String {
        if self.config.line.commands == Commands::Off {
            return command.to_owned();
        }
        let script = nosh_line::parse(command, nosh_line::Options::default());
        let painted = nosh_highlight::paint(command, usize::MAX, &script, &MadeUp, &Options);
        let mut out = String::new();
        let mut at = 0;
        for region in painted.regions {
            out.push_str(command.get(at..region.span.start).unwrap_or_default());
            out.push_str(&self.theme.sgr(region.kind));
            out.push_str(region.span.of(command));
            out.push_str("\x1b[0m");
            at = region.span.end;
        }
        out.push_str(command.get(at..).unwrap_or_default());
        out
    }

    /// A prompt and what is being written in it.
    pub fn live(&self, facts: &Facts, command: &str) -> Block {
        self.written(&scenes::dressed(facts, &self.config), command)
            .0
    }

    /// The rows of a prompt, in which one and from which column the command is,
    /// and where each piece is.
    pub(crate) fn written(
        &self,
        facts: &Facts,
        command: &str,
    ) -> (Block, (usize, usize), Vec<Place>) {
        let drawn = draw(facts, &self.config, &self.theme, &self.canvas);
        let used = nosh_prompt::text::width(command);
        let mut line = drawn.left.ansi(&self.theme) + &self.line(command);
        if let Some(right) = drawn.right_for(used, &self.canvas) {
            let blank = self
                .canvas
                .columns
                .saturating_sub(drawn.at() + used + right.width() + self.canvas.indent);
            line.push_str(&" ".repeat(blank));
            line.push_str(&right.ansi(&self.theme));
        }
        // What is over the line can have more than one row.
        let ansi = |text: &nosh_prompt::text::Text| {
            let all = text.ansi(&self.theme);
            all.split('\n').map(str::to_owned).collect::<Vec<_>>()
        };
        let mut rows = Vec::new();
        rows.extend(drawn.above.iter().flat_map(ansi));
        let place = (rows.len(), drawn.at());
        rows.push(line);
        rows.extend(drawn.below.iter().flat_map(ansi));
        (rows, place, drawn.places(used, &self.canvas))
    }

    /// Two commands of every day, with the aliases of the tools and without.
    pub fn everyday(&self, aliases: bool) -> Block {
        let some = |key: &str| self.tool(key).into_iter().take(4);
        let mut rows = vec![self.past("ls", "14:30")];
        if aliases {
            rows.extend(some("alias-ls"));
        } else {
            rows.push("app.apk  backup.zip  captura.pcap  hosts  loot".to_owned());
        }
        rows.push(self.past("cat puertos.sh", "14:31"));
        if aliases {
            rows.extend(some("alias-cat"));
        } else {
            rows.push("#!/usr/bin/env bash".to_owned());
        }
        rows
    }

    /// A command that already ran.
    pub fn past(&self, command: &str, time: &str) -> String {
        let drawn = draw(&Facts::default(), &self.config, &self.theme, &self.canvas);
        let mark = drawn.past.ansi(&self.theme).replace("14:32", time);
        mark + &self.line(command)
    }

    /// What the terminal shows while a part is open, the most telling first: it
    /// is cut where the room ends.
    pub fn part(&self, part: Part) -> Vec<Block> {
        match part {
            Part::Shape | Part::Pieces | Part::Terminal => scenes::shape()
                .iter()
                .map(|(facts, command)| self.live(facts, command))
                .collect(),
            Part::Palette | Part::Line => {
                let mut blocks = vec![self.failed("nmap -sV $TARGET")];
                let times = ["14:20", "14:26", "14:30", "14:31", "14:33"];
                for (line, time) in scenes::COLORS.iter().zip(times) {
                    blocks.push(vec![self.past(line, time)]);
                }
                blocks
            }
            Part::Past => self.history(),
            Part::Tools => vec![self.tool("lsd"), self.tool("bat")],
        }
    }

    /// A prompt with every piece there is saying something.
    pub fn everything(&self) -> Block {
        self.live(&scenes::full(), "")
    }

    /// A prompt in the middle of the work, with something at each side.
    pub fn busy(&self) -> Block {
        self.live(&scenes::busy(), "")
    }

    /// A few commands, as they are left when the next ones come.
    pub fn history(&self) -> Vec<Block> {
        let keep = self.config.prompt.keep;
        let mut blocks = Vec::new();
        for scene in scenes::history() {
            let whole = match keep {
                Keep::None => false,
                Keep::Moved => scene.moved,
                Keep::All => true,
            };
            let mut rows = if whole {
                self.live(&scene.facts, scene.command)
            } else {
                vec![self.past(scene.command, scene.time)]
            };
            rows.extend(scene.output.map(str::to_owned));
            blocks.push(rows);
        }
        blocks.push(self.live(&scenes::named("Con target"), ""));
        blocks
    }

    /// What tells an answer from the others, drawn with it already chosen.
    /// Nothing, when it is told by colors or by its name.
    pub fn answer(&self, ask: &Ask, at: usize) -> Block {
        let new = self.of(&ask.answer(&self.config, at));
        let name = ask.key.split('.').nth(1).and_then(Piece::named);
        match (ask.shown, name) {
            (Shown::Piece, Some(piece)) => vec![new.piece(piece)],
            (Shown::Tool, _) => new.tool(&ask.key),
            (shown, _) => new.shown(shown),
        }
    }

    /// How many rows it takes to tell each answer from the others: with three
    /// one sees what it is, and what is long needs no more than that.
    pub fn enough(&self, ask: &Ask) -> usize {
        let all: Vec<Block> = (0..ask.answers().len())
            .map(|n| self.answer(ask, n))
            .collect();
        let most = all.iter().map(Vec::len).max().unwrap_or(0);
        if ask.shown != Shown::Tool {
            return most;
        }
        let told = |rows: usize| {
            let first = |block: &Block| block.iter().take(rows).cloned().collect::<Vec<_>>();
            all.iter().enumerate().all(|(n, one)| {
                let others = &all[n + 1..];
                others
                    .iter()
                    .all(|other| one == other || first(one) != first(other))
            })
        };
        (3..most).find(|rows| told(*rows)).unwrap_or(most)
    }

    /// The drawing of an answer in so many rows and in the columns there are,
    /// for what a tool writes, which is longer: its rows are cut, and seen from
    /// where the answers can be told apart.
    pub fn fitted(&self, ask: &Ask, at: usize, rows: usize) -> Block {
        if ask.shown != Shown::Tool {
            return self.answer(ask, at);
        }
        let columns = self.canvas.columns;
        let all: Vec<Block> = (0..ask.answers().len())
            .map(|n| self.answer(ask, n).into_iter().take(rows).collect())
            .collect();
        let from = |at: usize| -> Vec<Block> {
            let part = |block: &Block| block.iter().map(|r| cut(r, at, columns)).collect();
            all.iter().map(part).collect()
        };
        let mut seen = from(0);
        let alike = |seen: &[Block]| {
            (1..all.len()).any(|n| (0..n).any(|m| all[n] != all[m] && seen[n] == seen[m]))
        };
        if alike(&seen) {
            let long = all
                .iter()
                .flatten()
                .map(|row| cells(row))
                .max()
                .unwrap_or(0);
            seen = from(long.saturating_sub(columns));
        }
        seen.get(at).cloned().unwrap_or_default()
    }

    /// The ones worth asking, each told by what can be seen of it: one that
    /// changes nothing with the rest as it is goes out, and one that is only
    /// told by its name says so.
    pub fn worth(&self, asks: Vec<Ask>) -> Vec<Ask> {
        let mut all = Vec::new();
        for mut ask in asks {
            if !ask.answers().is_empty() && !self.matters(&ask) {
                if matches!(ask.shown, Shown::Look | Shown::Prompt | Shown::Sign) {
                    continue;
                }
                ask.shown = Shown::Name;
            }
            all.push(self.apart(ask));
        }
        all
    }

    /// Without the answers that are drawn as another one, now that the rest is
    /// as it is. The one it has is always there.
    fn apart(&self, mut ask: Ask) -> Ask {
        if !matches!(ask.shown, Shown::Prompt | Shown::Sign) {
            return ask;
        }
        let drawn: Vec<Block> = (0..ask.answers().len())
            .map(|n| self.whole(&ask, n))
            .collect();
        let like = |n: usize, m: usize| n != m && drawn[n] == drawn[m];
        let keep: Vec<bool> = (0..drawn.len())
            .map(|n| match ask.now {
                Some(now) if n == now => true,
                Some(now) if like(n, now) => false,
                _ => !(0..n).any(|m| like(n, m)),
            })
            .collect();
        ask.now = ask
            .now
            .map(|now| keep[..now].iter().filter(|k| **k).count());
        if let What::Answers(all) = &mut ask.takes {
            let mut each = keep.iter();
            all.retain(|_| each.next().is_none_or(|k| *k));
        }
        ask
    }

    /// An answer with room for all of it, and a prompt with everything.
    fn whole(&self, ask: &Ask, at: usize) -> Block {
        let wide = self.wide(100);
        let mut rows = wide.answer(ask, at);
        if matches!(ask.shown, Shown::Prompt | Shown::Look) {
            rows.extend(wide.of(&ask.answer(&wide.config, at)).everything());
        }
        rows
    }

    pub fn shown(&self, shown: Shown) -> Block {
        match shown {
            Shown::Look => {
                let command = match self.config.prompt.shape().rows {
                    Rows::One => "ls",
                    Rows::Above | Rows::Below => "nmap -sV $TARGET",
                };
                self.live(&scenes::sample(), command)
            }
            Shown::Prompt => {
                let mut facts = scenes::together();
                // In a single row this short, a target leaves only the folder
                // at the left, and there would be nothing to see together.
                if self.config.prompt.shape().rows == Rows::One {
                    facts.target = None;
                }
                self.live(&facts, "ls")
            }
            Shown::Font => {
                let all = self.with(|c| c.prompt.reshape.icons = Some(Icons::Many));
                all.live(&scenes::busy(), "")
            }
            Shown::Sign => {
                let alone = self.with(|c| {
                    c.prompt.pieces = vec![Piece::Dir];
                    c.prompt.lists = Lists::default();
                });
                alone.live(&scenes::sample(), "ls")
            }
            Shown::Past => {
                let mut rows: Block = Vec::new();
                for block in self.history() {
                    if self.config.prompt.spacing && !rows.is_empty() {
                        rows.push(String::new());
                    }
                    rows.extend(block);
                }
                rows
            }
            Shown::Line => vec![self.line(scenes::ONE)],
            Shown::Swatch | Shown::Hue(_) | Shown::Piece | Shown::Tool | Shown::Name => Vec::new(),
        }
    }

    /// Whether it is worth asking: some of its answers are seen different from
    /// the others.
    pub fn matters(&self, ask: &Ask) -> bool {
        // What is told by its colors or by its name always is.
        if matches!(ask.shown, Shown::Swatch | Shown::Hue(_) | Shown::Name) {
            return true;
        }
        let first = self.whole(ask, 0);
        (1..ask.answers().len()).any(|at| self.whole(ask, at) != first)
    }

    /// The colors of its palette, as many as the terminal has.
    pub fn colors(&self) -> [Color; 8] {
        COLORS.map(|token| self.color(token))
    }

    pub fn color(&self, token: Token) -> Color {
        self.theme.palette.color(token).at(self.theme.depth)
    }

    /// What the setting of a tool does, as that tool would write it.
    pub fn tool(&self, key: &str) -> Block {
        let wear = nosh_tools::Wear::of(&self.config, &self.theme);
        let yours = nosh_tools::Yours::default();
        let wide = self.canvas.columns;
        // The day the drawings of the design are of: nothing is asked of the
        // machine.
        const NOW: i64 = 1_798_400_000;
        let lines = nosh_tools::shown(key).draw(&wear, &self.config, &yours, wide, NOW);
        let row = |line: nosh_tools::Line| {
            let each = line
                .into_iter()
                .map(|(style, text)| format!("{}{text}\x1b[0m", style.sgr(self.theme.depth)));
            each.collect()
        };
        lines.into_iter().map(row).collect()
    }

    pub fn ink(&self, text: &str, token: Token, bold: bool) -> String {
        let style = Style {
            fg: self.theme.palette.color(token),
            bg: Color::Default,
            bold,
            ..Style::default()
        };
        format!("{}{text}\x1b[0m", style.sgr(self.theme.depth))
    }

    /// The palette of the terminal the drawings are over: the one of who has
    /// not asked for a theme, when it only has its own sixteen.
    pub fn palette(&self) -> Palette {
        match self.theme.palette.mode {
            Mode::Ansi => Palette::with(self.system, &self.config.look),
            _ => self.theme.palette.clone(),
        }
    }

    /// What a piece says when it has everything to say.
    pub fn piece(&self, piece: Piece) -> String {
        self.said(piece, scenes::full())
    }

    /// The same, for what one of its options does to be seen.
    pub fn option(&self, piece: Piece) -> String {
        self.said(piece, scenes::cuttable(scenes::full()))
    }

    fn said(&self, piece: Piece, facts: Facts) -> String {
        // All of them are at the right in this layout, and come alone.
        let mut alone = self.with(|c| {
            c.prompt.take(Layout::Side);
            c.prompt.lists = Lists::default();
            c.prompt.pieces = vec![piece];
        });
        alone.canvas.columns = 120;
        let mut facts = scenes::dressed(&facts, &alone.config);
        if piece == Piece::Result {
            // How long it took is of another one.
            facts.took = None;
        }
        let drawn = draw(&facts, &alone.config, &alone.theme, &alone.canvas);
        let whole = drawn.right.first();
        whole.map_or_else(String::new, |right| right.ansi(&self.theme))
    }

    pub fn failed(&self, command: &str) -> Block {
        self.live(&scenes::named("Falló"), command)
    }
}

/// Without the escape sequences, how many cells a row has.
fn cells(row: &str) -> usize {
    let mut parts = row.split('\x1b');
    let first = parts.next().unwrap_or_default().chars().count();
    let text = parts.filter_map(|part| part.split_once('m'));
    first + text.map(|(_, text)| text.chars().count()).sum::<usize>()
}

/// A row in no more than so many columns: with something in the place of what
/// does not fit.
pub fn clip(row: &str, columns: usize) -> String {
    if cells(row) <= columns {
        return row.to_owned();
    }
    cut(row, 0, columns.saturating_sub(1)) + "…"
}

/// So many columns of a row, with the colors they have.
pub(crate) fn cut(row: &str, from: usize, columns: usize) -> String {
    let mut out = String::new();
    let mut at = 0;
    let mut chars = row.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            out.push(c);
            for c in chars.by_ref() {
                out.push(c);
                if c == 'm' {
                    break;
                }
            }
        } else {
            if (from..from + columns).contains(&at) {
                out.push(c);
            }
            at += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preview(columns: usize) -> Preview {
        let canvas = Canvas {
            columns,
            ..Canvas::default()
        };
        Preview::new(&Config::default(), Mode::Dark, Depth::True, canvas)
    }

    /// Without the escape sequences.
    fn plain(ansi: &str) -> String {
        let mut out = String::new();
        let mut rest = ansi;
        while let Some(at) = rest.find('\x1b') {
            out.push_str(&rest[..at]);
            rest = rest[at..].split_once('m').map_or("", |r| r.1);
        }
        out + rest
    }

    #[test]
    fn each_part_has_a_prompt_and_a_line_with_its_colors() {
        let preview = preview(90);
        for part in crate::menu::parts() {
            let blocks = preview.part(part);
            let rows: Vec<String> = blocks.concat().iter().map(|r| plain(r)).collect();
            if part != Part::Tools {
                let prompt = |r: &String| r.contains("~/olmeca/scans") && r.contains('❯');
                assert!(rows.iter().any(prompt), "{part:?}: {rows:#?}");
                assert!(rows.iter().any(|r| r.contains("$TARGET")), "{part:?}");
            }
        }
        let wide = |row: &String| nosh_prompt::text::width(&plain(row));
        let shape = preview.part(Part::Shape).concat();
        assert!(shape.iter().all(|r| wide(r) <= 90));
        assert!(plain(&shape[0]).contains("nmap -sV $TARGET"));
    }

    #[test]
    fn what_changes_nothing_is_not_asked() {
        let preview = preview(80);
        let matters = |preview: &Preview, key: &str| {
            let asks = crate::menu::asks(&preview.config, Part::Shape);
            preview.worth(asks).iter().any(|a| a.key == key)
        };
        // Without a background there is nothing to give an end to, nor air
        // in a line that has the command.
        assert!(matters(&preview, "fill") && matters(&preview, "mark"));
        assert!(!matters(&preview, "ends") && !matters(&preview, "gap"));
        let islands = preview.with(|c| c.prompt.take(Layout::Islands));
        assert!(matters(&islands, "ends") && matters(&islands, "gap"));
    }

    /// With the tunnel before git, which are the two pieces that are together.
    #[test]
    fn what_goes_between_two_pieces_is_seen_in_a_small_terminal() {
        let small = preview(44).with(|c| nosh_config::describe::ARRANGEMENTS[1].take(c));
        let asks = small.worth(crate::menu::asks(&small.config, Part::Shape));
        let joint = asks.iter().find(|a| a.key == "joint").unwrap();
        let drawn: Vec<Block> = (0..joint.answers().len())
            .map(|n| small.answer(joint, n))
            .collect();
        for (n, one) in drawn.iter().enumerate() {
            assert!(!drawn[..n].contains(one), "{one:?}");
        }
    }

    #[test]
    fn what_is_past_stays_whole_or_not() {
        use nosh_config::section::Past;
        let rows = |keep| {
            let preview = preview(60).with(|c| {
                c.prompt.keep = keep;
                c.prompt.past = Past::Dot;
            });
            let rows = preview.history().concat();
            rows.iter().filter(|r| plain(r).starts_with('•')).count()
        };
        let all = rows(Keep::None);
        assert!(all > 1 && rows(Keep::Moved) < all && rows(Keep::Moved) > 0);
        assert_eq!(rows(Keep::All), 0);
    }

    #[test]
    fn a_row_is_cut_and_not_its_colors() {
        let row = "\x1b[1mabcd\x1b[0m ef";
        assert_eq!(cut(row, 0, 3), "\x1b[1mabc\x1b[0m");
        assert_eq!(cut(row, 3, 3), "\x1b[1md\x1b[0m e");
        assert_eq!((cut("ab", 0, 3), cells(row)), ("ab".to_owned(), 7));
        assert_eq!(clip(row, 7), row);
        assert_eq!(clip(row, 3), "\x1b[1mab\x1b[0m…");
    }

    #[test]
    fn a_line_keeps_its_text() {
        for (_, commands) in nosh_config::section::line::COMMANDS {
            let preview = preview(64).with(|c| c.line.commands = *commands);
            for line in scenes::COLORS {
                let painted = preview.line(line);
                assert_eq!(plain(&painted), *line);
                assert_eq!(painted != *line, *commands != Commands::Off);
            }
        }
    }

    #[test]
    fn what_is_wrong_is_seen() {
        let preview = preview(64);
        let wrong = preview.theme.sgr("command.unknown");
        let last = preview.line(
            scenes::COLORS
                .iter()
                .find(|l| l.starts_with("gobster"))
                .unwrap(),
        );
        for text in ["gobster", "/usr/share/wordlist/common.txt", "--treads"] {
            assert!(last.contains(&format!("{wrong}{text}")), "{text}: {last}");
        }
    }

    #[test]
    fn each_piece_has_something_to_say() {
        let preview = preview(80);
        for (piece, said) in [
            (Piece::Result, "× 1"),
            (Piece::Machine, "hacking"),
            (Piece::Dir, "~/olmeca/scans"),
            (Piece::Git, "main !1"),
            (Piece::Vpn, "10.10.14.7"),
            (Piece::Target, "10.10.11.42"),
            (Piece::Took, "4m 12s"),
            (Piece::Python, "py olmeca 3.13.1"),
        ] {
            assert_eq!(plain(&preview.piece(piece)), said);
        }
        // With its own options.
        let hours = preview.with(|c| {
            let time = c.prompt.own.entry(Piece::Time).or_default();
            time.set("seconds", Some("true"));
        });
        assert_eq!(plain(&hours.piece(Piece::Time)), "14:32:07");
    }
}
