//! A piece of terminal, as text with escape sequences.

use crate::scenes;
use crate::world::{MadeUp, Options};
use nosh_config::section::{Commands, Layout, Piece};
use nosh_config::{Config, Depth, Mode, Theme};
use nosh_prompt::{Canvas, Facts, draw};

/// The rows of one prompt. What does not fit in the window is left out by
/// whole blocks, never half a prompt.
pub type Block = Vec<String>;

pub struct Preview {
    pub config: Config,
    pub theme: Theme,
    pub canvas: Canvas,
}

impl Preview {
    /// `system` is the theme for who has not asked for one.
    pub fn new(config: &Config, system: Mode, depth: Depth, canvas: Canvas) -> Self {
        Self {
            config: config.clone(),
            theme: Theme::new(config, system, depth),
            canvas,
        }
    }

    /// The same with other settings.
    pub fn with(&self, change: impl FnOnce(&mut Config)) -> Self {
        let mut config = self.config.clone();
        change(&mut config);
        Self::new(
            &config,
            self.theme.palette.mode,
            self.theme.depth,
            self.canvas,
        )
    }

    /// The same in another width.
    pub fn wide(&self, columns: usize) -> Self {
        let mut other = self.with(|_| ());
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
        let ansi = |text: &nosh_prompt::text::Text| text.ansi(&self.theme);
        let mut rows = Vec::new();
        rows.extend(drawn.above.as_ref().map(ansi));
        rows.push(line);
        rows.extend(drawn.below.as_ref().map(ansi));
        rows
    }

    /// A command that already ran.
    pub fn past(&self, command: &str, time: &str) -> String {
        let drawn = draw(&Facts::default(), &self.config, &self.theme, &self.canvas);
        let mark = drawn.past.ansi(&self.theme).replace("14:32", time);
        mark + &self.line(command)
    }

    /// What the page of the shape shows. `small`: only what fits in little
    /// room.
    pub fn shape(&self, small: bool) -> Vec<Block> {
        let (command, output) = scenes::PAST;
        let mut blocks = vec![vec![self.past(command, "14:30"), output.to_owned()]];
        let skip = if small { scenes::SMALL } else { 0 };
        for (facts, command) in scenes::shape().iter().skip(skip) {
            blocks.push(self.live(facts, command));
        }
        blocks
    }

    /// What the page of the colors shows: command lines, and a prompt after
    /// something went wrong. `small`: first the ones that have it all, theirs,
    /// mine and what is wrong.
    pub fn colors(&self, small: bool) -> Vec<Block> {
        let mut blocks: Vec<Block> = scenes::COLORS
            .iter()
            .enumerate()
            .map(|(n, line)| vec![self.past(line, &format!("14:{}", 31 + 3 * n))])
            .collect();
        let failed = self.live(&scenes::named("Falló"), "");
        if small {
            blocks.swap(0, scenes::BEST);
            blocks.insert(1, failed);
        } else {
            blocks.push(failed);
        }
        blocks
    }

    /// A layout, with the least that tells it from the others.
    pub fn layout(&self, layout: Layout) -> Block {
        let command = match layout {
            Layout::Classic | Layout::Side => "ls",
            Layout::Above | Layout::Below => "nmap -sV $TARGET",
        };
        self.with(|c| c.prompt.layout = layout)
            .live(&scenes::sample(), command)
    }

    /// The same line in one of the ways to color it.
    pub fn commands(&self, commands: Commands) -> String {
        self.with(|c| c.line.commands = commands).line(scenes::ONE)
    }

    /// What a piece says when it has everything to say.
    pub fn piece(&self, piece: Piece) -> String {
        let facts = scenes::full();
        let of = |layout, facts: &Facts| {
            let alone = self.with(|c| {
                c.prompt.layout = layout;
                c.prompt.pieces = vec![piece];
            });
            draw(facts, &alone.config, &alone.theme, &alone.canvas)
        };
        match piece {
            Piece::Result | Piece::Vpn | Piece::Target => of(Layout::Classic, &facts)
                .right
                .first()
                .map(|right| right.ansi(&self.theme))
                .unwrap_or_default(),
            // At the right in this layout, so that they come alone too.
            Piece::Machine | Piece::Dir | Piece::Git => of(Layout::Side, &facts)
                .right
                .first()
                .map(|right| right.ansi(&self.theme))
                .unwrap_or_default(),
        }
    }

    /// A prompt that has everything to say.
    pub fn everything(&self) -> Block {
        self.live(&scenes::full(), "")
    }

    /// The situation most of the time: a tunnel, a target, their folder.
    pub fn working(&self, command: &str) -> Block {
        self.live(&scenes::named("Con target"), command)
    }

    pub fn failed(&self, command: &str) -> Block {
        self.live(&scenes::named("Falló"), command)
    }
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
    fn the_situations_of_the_design() {
        let rows: Vec<String> = preview(64)
            .shape(false)
            .concat()
            .iter()
            .map(|r| plain(r))
            .collect();
        for row in &rows {
            println!("{row}");
            assert!(nosh_prompt::text::width(row) <= 64, "{row}");
        }
        assert_eq!(rows.len(), 11);
        assert!(rows[0].starts_with("❯ ip -br a show tun0"));
        assert!(rows[4].contains("nmap -sV $TARGET   10.10.14.7  10.10.11.42"));
        assert!(rows[5].contains("4m 12s"));
        assert!(rows[6].contains("× 1"));
        assert!(rows[10].contains("www-data@web01"));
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
        let last = preview.line(scenes::COLORS[4]);
        for text in ["gobster", "/usr/share/wordlist/common.txt", "--treads"] {
            assert!(last.contains(&format!("{wrong}{text}")), "{text}: {last}");
        }
    }

    #[test]
    fn each_piece_has_something_to_say() {
        let preview = preview(80);
        for (piece, said) in [
            (Piece::Result, "× 1  4m 12s"),
            (Piece::Machine, "hacking"),
            (Piece::Dir, "~/olmeca/scans"),
            (Piece::Git, "main !1"),
            (Piece::Vpn, "10.10.14.7"),
            (Piece::Target, "10.10.11.42"),
        ] {
            assert_eq!(plain(&preview.piece(piece)), said);
        }
    }
}
