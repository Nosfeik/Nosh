//! Lines inside a line: `sh -c '...'`, `ssh host ...`, `find -exec ... \;`,
//! `alias x='...'`, `bash <<EOF`. Each is read and painted as what it is.

use crate::command::Lookup;
use crate::paint::{Painter, Reads, without_holes};
use crate::place::Place;
use crate::world::World;
use nosh_line::{Aliases, Cooked, Item, ItemKind, Options, Part, RedirectKind, Script, Span, Word};

/// Lines are followed this deep, no more.
const DEEPEST: u8 = 4;

/// What `sh` and `bash` have built in, zsh's aside.
const BUILTINS: &[&str] = &[
    ".",
    ":",
    "[",
    "alias",
    "bg",
    "bind",
    "break",
    "builtin",
    "caller",
    "cd",
    "command",
    "compgen",
    "complete",
    "compopt",
    "continue",
    "declare",
    "dirs",
    "disown",
    "echo",
    "enable",
    "eval",
    "exec",
    "exit",
    "export",
    "false",
    "fc",
    "fg",
    "getopts",
    "hash",
    "help",
    "history",
    "jobs",
    "kill",
    "let",
    "local",
    "logout",
    "mapfile",
    "popd",
    "printf",
    "pushd",
    "pwd",
    "read",
    "readarray",
    "readonly",
    "return",
    "set",
    "shift",
    "shopt",
    "source",
    "suspend",
    "test",
    "times",
    "trap",
    "true",
    "type",
    "typeset",
    "ulimit",
    "umask",
    "unalias",
    "unset",
    "wait",
];

pub(crate) fn is_builtin_of_sh(name: &str) -> bool {
    BUILTINS.binary_search(&name).is_ok()
}

fn is_shell(tool: &str) -> bool {
    matches!(
        tool,
        "sh" | "bash" | "zsh" | "dash" | "ash" | "ksh" | "mksh" | "rbash"
    )
}

/// Another command among the arguments of one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Found {
    /// It ends at a `;` or a `+`, as in `find -exec`.
    pub until: bool,
    /// It runs on another machine, or in a container.
    pub away: bool,
}

impl Found {
    pub fn rest(away: bool) -> Self {
        Self { until: false, away }
    }
}

/// Follows the arguments of a command to find where another one starts.
pub(crate) struct Opens<'t> {
    tool: &'t str,
    /// The words that are neither options nor their values.
    words: usize,
    first: String,
    owed: bool,
    /// The next word is a whole line.
    line: bool,
    /// The next word starts a command.
    command: bool,
    done: bool,
}

/// The options of each that take the next word, for what is counted here.
fn takes_next(tool: &str, word: &str) -> bool {
    let options: &[&str] = match tool {
        "sshpass" => &["-p", "-f", "-d", "-P"],
        "ssh" | "mosh" => &[
            "-p", "-i", "-F", "-l", "-L", "-R", "-D", "-J", "-o", "-b", "-B", "-c", "-E", "-e",
            "-I", "-m", "-O", "-Q", "-S", "-W", "-w",
        ],
        "docker" | "podman" | "nerdctl" | "exegol" => &[
            "-p",
            "--publish",
            "-v",
            "--volume",
            "-e",
            "--env",
            "--add-host",
            "--dns",
            "--env-file",
            "--name",
            "-u",
            "--user",
            "-w",
            "--workdir",
            "--network",
            "--net",
            "--entrypoint",
            "-h",
            "--hostname",
            "--cap-add",
            "--cap-drop",
            "--device",
            "-l",
            "--label",
            "-m",
            "--memory",
            "--cpus",
            "--mount",
            "--platform",
            "--restart",
            "--security-opt",
            "--ipc",
            "--pid",
            "--gpus",
            "--shm-size",
            "--tmpfs",
            "--ulimit",
        ],
        "parallel" => &[
            "-j",
            "--jobs",
            "-a",
            "--arg-file",
            "-S",
            "-I",
            "-N",
            "--colsep",
            "-C",
            "--timeout",
            "--delay",
        ],
        "trap" => &[],
        _ => &[],
    };
    options.contains(&word)
}

impl<'t> Opens<'t> {
    pub fn new(tool: &'t str) -> Self {
        Self {
            tool,
            words: 0,
            first: String::new(),
            owed: false,
            line: false,
            command: false,
            done: false,
        }
    }

    pub fn is_shell(&self) -> bool {
        is_shell(self.tool)
    }

    /// Whether another command starts at this word. Every argument goes
    /// through here once.
    pub fn see(&mut self, text: &str) -> Option<Found> {
        if self.done || self.line {
            return None;
        }
        if std::mem::take(&mut self.command) {
            self.done = self.tool != "find";
            return Some(Found {
                until: self.tool == "find",
                away: matches!(self.tool, "kubectl" | "oc"),
            });
        }
        if std::mem::take(&mut self.owed) {
            return None;
        }
        match self.tool {
            "find" => {
                self.command = matches!(text, "-exec" | "-execdir" | "-ok" | "-okdir");
                return None;
            }
            "kubectl" | "oc" => {
                self.command = text == "--";
                return None;
            }
            "kitty" | "alacritty" | "xterm" | "foot" => {
                self.command = text == "-e";
                return None;
            }
            _ => {}
        }
        if text.len() > 1 && text.starts_with('-') {
            self.owed = takes_next(self.tool, text);
            return None;
        }
        self.words += 1;
        let found = match (self.tool, self.words) {
            ("sshpass" | "parallel" | "entr", 1) => Some(Found::rest(false)),
            ("eval", 1) if !text.contains([' ', '\u{FFFC}']) => Some(Found::rest(false)),
            ("ssh" | "mosh", 2) => Some(Found::rest(true)),
            ("docker" | "podman" | "nerdctl" | "exegol", 1) => {
                text.clone_into(&mut self.first);
                None
            }
            ("docker" | "podman" | "nerdctl" | "exegol", 3)
                if matches!(self.first.as_str(), "exec" | "run") =>
            {
                Some(Found::rest(true))
            }
            _ => None,
        };
        self.done = found.is_some();
        found
    }

    /// Whether this word holds a whole line: the one after `bash -c`.
    pub fn holds_line(&mut self, text: &str) -> bool {
        if std::mem::take(&mut self.line) {
            self.done = true;
            return true;
        }
        if self.done {
            return false;
        }
        match self.tool {
            "eval" => self.words == 1 && text.contains(' '),
            "trap" => self.words == 1 && text != "-" && !text.starts_with('-'),
            "hyperfine" => !text.starts_with('-') && text.contains(' '),
            "su" | "script" | "flock" => {
                self.line = matches!(text, "-c" | "--command");
                false
            }
            _ if self.is_shell() => {
                // `-c`, `-lc`, `-xec`
                self.line = text.len() < 8
                    && text.contains('c')
                    && text.strip_prefix('-').is_some_and(|t| {
                        !t.is_empty() && t.bytes().all(|b| b.is_ascii_alphabetic())
                    });
                false
            }
            _ => false,
        }
    }

    pub fn reads(&self) -> Reads {
        if matches!(self.tool, "eval" | "trap") {
            Reads::Ours
        } else {
            Reads::Another
        }
    }
}

/// The aliases, for the reader of lines.
struct Known<'w>(&'w dyn World);

impl Aliases for Known<'_> {
    fn alias(&self, name: &str) -> Option<&str> {
        self.0.alias(name)
    }
}

impl Painter<'_> {
    /// Paints as a command the words that start at the first of `rest`. Gives
    /// how many of them it took.
    pub(crate) fn line_in_words(&mut self, rest: &[usize], script: &Script, found: Found) -> usize {
        if self.depth >= DEEPEST {
            return rest.len();
        }
        self.depth += 1;
        let word = |index: &usize| script.items.get(*index).and_then(Item::word);
        let texts: Vec<String> = rest
            .iter()
            .filter_map(word)
            .map(|w| w.cook(self.line).text)
            .collect();
        let end = if found.until {
            texts
                .iter()
                .position(|t| t == ";" || t == "+")
                .unwrap_or(rest.len())
        } else {
            rest.len()
        };
        let place = found
            .away
            .then(|| std::mem::replace(&mut self.place, Place::elsewhere()));
        // `ssh host 'ls | wc'`: the whole line in one word.
        let whole = end == 1 && texts.first().is_some_and(|t| t.contains([' ', '|', ';']));
        if let Some(only) = rest.first().filter(|_| whole).and_then(word) {
            self.line_in_word(only, 0, Reads::Another, found.away);
        } else {
            let mut at = 0;
            let mut lookup = Lookup::Program;
            // `find -exec sudo rm {} \;`
            while let Some(spec) = texts
                .get(at)
                .filter(|_| at < end)
                .and_then(|t| nosh_line::prefix::find(t))
            {
                if let Some(word) = word(&rest[at]) {
                    self.regions.paint(word.span, "prefix");
                }
                if spec.name == "sudo" {
                    lookup = Lookup::Root;
                }
                at += 1;
                while let Some(option) = texts.get(at).filter(|t| at < end && t.starts_with('-')) {
                    if let Some(word) = word(&rest[at]) {
                        self.regions.paint(word.span, "option");
                    }
                    at += 1 + usize::from(spec.valued.contains(&option.as_str()));
                }
                at += usize::from(spec.words);
            }
            if at < end {
                let keywords = if found.until || matches!(texts[at].as_str(), "parallel") {
                    vec!["{}".to_owned()]
                } else {
                    Vec::new()
                };
                self.run(rest[at], &rest[at + 1..end], script, lookup, keywords);
            }
        }
        if let Some(place) = place {
            self.place = place;
        }
        self.depth -= 1;
        if end < rest.len() {
            if let Some(sign) = word(&rest[end]) {
                self.regions.paint(sign.span, "separator");
            }
            return end + 1;
        }
        rest.len()
    }

    /// Paints a word that is a line.
    pub(crate) fn line_in_word(&mut self, word: &Word, from: usize, reads: Reads, away: bool) {
        self.line_in_cooked(&word.cook(self.line), from, reads, away);
    }

    pub(crate) fn line_in_cooked(
        &mut self,
        cooked: &Cooked,
        from: usize,
        reads: Reads,
        away: bool,
    ) {
        let Some(text) = cooked.text.get(from..) else {
            return;
        };
        let whole = cooked.source(from, cooked.text.len());
        let cursor = if whole.touches(self.cursor) {
            cooked.offset(self.cursor).saturating_sub(from)
        } else {
            usize::MAX
        };
        let map = |start: usize, end: usize| cooked.source(from + start, from + end);
        self.nested(text, cursor, reads, away, &map);
    }

    /// Reads and paints `text`, which is a line, and puts its colors where
    /// `map` says that each piece of it came from.
    fn nested(
        &mut self,
        text: &str,
        cursor: usize,
        reads: Reads,
        away: bool,
        map: &dyn Fn(usize, usize) -> Span,
    ) {
        if self.depth >= DEEPEST || text.trim().is_empty() {
            return;
        }
        let options = Options {
            comments: true,
            history: false,
        };
        let away = away || self.place.is_elsewhere();
        let script = if reads == Reads::Ours {
            nosh_line::parse_with(text, options, &Known(self.world))
        } else {
            nosh_line::parse(text, options)
        };
        let mut inner = Painter::new(text, cursor, self.world, self.oracle);
        inner.reads = reads;
        inner.depth = self.depth + 1;
        inner.known.clone_from(&self.known);
        inner.place = if away {
            Place::elsewhere()
        } else {
            self.place.clone()
        };
        inner.script(&script);
        // The string it was goes away; the variables in it are painted.
        for (at, length) in without_holes(text, 0, text.len()) {
            self.regions.clear(map(at, at + length));
        }
        for region in inner.regions.list() {
            for (at, length) in without_holes(text, region.span.start, region.span.end) {
                self.regions.paint(map(at, at + length), region.kind);
            }
        }
        for name in inner.unknown_vars {
            self.ask(&name);
        }
    }

    /// `bash <<EOF`, `ssh host <<'EOF'`: a here-document that a shell reads.
    pub(crate) fn here_document(
        &mut self,
        body: Span,
        expansions: &[Part],
        script: &Script,
        item: &Item,
    ) {
        let opens = |index: &usize| {
            script.items.get(*index).is_some_and(
                |i| matches!(i.kind, ItemKind::Redirect(r) if r.kind == RedirectKind::HereDoc),
            )
        };
        let owner = script
            .commands
            .iter()
            .rev()
            .find(|c| c.span.end <= item.span.start && c.redirects.iter().any(opens));
        let Some(name) = owner
            .and_then(|c| c.name)
            .and_then(|n| script.items.get(n))
            .and_then(Item::word)
        else {
            return;
        };
        let tool = self.tool(&name.cook(self.line).text, Lookup::Shell);
        let away = tool.name == "ssh";
        let alone = owner.is_some_and(|c| {
            c.args.iter().all(|i| {
                script
                    .items
                    .get(*i)
                    .is_some_and(|i| i.span.of(self.line).starts_with('-'))
            })
        });
        if !(away || (is_shell(&tool.name) && alone)) {
            return;
        }
        let cursor = if body.touches(self.cursor) {
            self.cursor - body.start
        } else {
            usize::MAX
        };
        let map = |start: usize, end: usize| Span::new(body.start + start, body.start + end);
        self.nested(body.of(self.line), cursor, Reads::Another, away, &map);
        // Those of a tag without quotes are this shell's.
        self.parts(expansions);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_list_is_sorted() {
        assert!(super::BUILTINS.is_sorted());
    }
}
