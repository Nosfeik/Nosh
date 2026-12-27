//! Puts words and signs together: what is a command, what is an argument,
//! what is still open.

use crate::expand::{Arith, Mode, assignment};
use crate::prefix::{self, PrefixSpec};
use crate::{
    Aliases, Command, Item, ItemKind, NoAliases, Op, Options, Part, PartKind, Prefix, Redirect,
    RedirectKind, Role, Script, Span, Word,
};

pub fn parse(src: &str, opts: Options) -> Script {
    parse_with(src, opts, &NoAliases)
}

/// Like [`parse`], with the shell's aliases: after `alias s=sudo`, the word
/// that follows `s` is a command too.
pub fn parse_with(src: &str, opts: Options, aliases: &dyn Aliases) -> Script {
    let mut reader = Reader {
        src,
        b: src.as_bytes(),
        pos: 0,
        end: src.len(),
        depth: 0,
        opts,
        aliases,
    };
    reader.script(Until::End)
}

pub(crate) struct Reader<'a> {
    pub src: &'a str,
    pub b: &'a [u8],
    pub pos: usize,
    /// Nothing from here on is read: the end of the line, or the backquote
    /// that closes what is being read.
    pub end: usize,
    pub depth: u32,
    pub opts: Options,
    pub aliases: &'a dyn Aliases,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Until {
    End,
    /// The `)` of a `$(`. It is left for the caller.
    Paren,
}

/// What the next word would be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Expect {
    Command,
    Args,
    LoopVar { seen: bool },
    LoopWords,
    CaseWord,
    CaseIn,
    CasePattern,
    Condition,
    FunctionName,
    Count,
    Elements,
}

/// What is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Block {
    Paren,
    /// `name=(`, and what to expect after it closes.
    Elements(Expect),
    /// `for x (`
    LoopParen,
    /// `[[ ( a || b ) ]]`
    ConditionParen,
    Brace,
    If,
    Loop,
    Case,
    Condition,
}

/// A prefix (`sudo`) whose command has not come yet.
struct Running {
    spec: &'static PrefixSpec,
    /// The next word is the value of an option.
    owed: bool,
    words: u8,
    options: bool,
}

struct HereDoc {
    tag: String,
    tabs: bool,
    /// `<<'EOF'`: nothing inside is expanded.
    quoted: bool,
}

struct State {
    items: Vec<Item>,
    commands: Vec<Command>,
    current: Command,
    prefix: Option<Running>,
    /// The command is `export`, `local`...: its arguments can be assignments.
    declares: bool,
    expect: Expect,
    blocks: Vec<Block>,
    /// The role of the next word when a redirection waits for its target.
    target: Option<Role>,
    here: Vec<HereDoc>,
    /// The line ends in `|`, `&&` or `||`: more has to come.
    dangling: bool,
    piped: bool,
}

impl Reader<'_> {
    pub(crate) fn at(&self, ahead: usize) -> Option<u8> {
        let at = self.pos + ahead;
        (at < self.end).then(|| self.b[at])
    }

    pub(crate) fn peek(&self) -> Option<u8> {
        self.at(0)
    }

    pub(crate) fn slice(&self, start: usize, end: usize) -> &str {
        self.src.get(start..end).unwrap_or_default()
    }

    fn take(&mut self, length: usize) -> Span {
        let span = Span::new(self.pos, (self.pos + length).min(self.end));
        self.pos = span.end;
        span
    }

    fn blanks(&mut self) {
        loop {
            match self.peek() {
                Some(b' ' | b'\t') => self.pos += 1,
                Some(b'\\') if self.at(1) == Some(b'\n') => self.pos += 2,
                _ => return,
            }
        }
    }

    pub(crate) fn script(&mut self, until: Until) -> Script {
        let start = self.pos;
        let mut st = State {
            items: Vec::new(),
            commands: Vec::new(),
            current: Command::default(),
            prefix: None,
            declares: false,
            expect: Expect::Command,
            blocks: Vec::new(),
            target: None,
            here: Vec::new(),
            dangling: false,
            piped: false,
        };
        let mut open_here = false;
        loop {
            self.blanks();
            let Some(c) = self.peek() else { break };
            match c {
                b'\n' => {
                    self.newline(&mut st);
                    for here in std::mem::take(&mut st.here) {
                        open_here |= !self.here_doc(&mut st, &here);
                    }
                }
                b';' => match self.at(1) {
                    Some(b';' | b'&' | b'|') => self.case_end(&mut st),
                    _ => self.operator(&mut st, 1, Op::End),
                },
                b'&' => match self.at(1) {
                    Some(b'&') => self.operator(&mut st, 2, Op::And),
                    Some(b'>') => self.redirect(&mut st, 0),
                    Some(b'!' | b'|') => self.operator(&mut st, 2, Op::Background),
                    _ => self.operator(&mut st, 1, Op::Background),
                },
                b'|' => match self.at(1) {
                    Some(b'|') => self.operator(&mut st, 2, Op::Or),
                    Some(b'&') => self.operator(&mut st, 2, Op::PipeAll),
                    _ => self.operator(&mut st, 1, Op::Pipe),
                },
                b'#' if self.opts.comments => {
                    let length = self.b[self.pos..self.end]
                        .iter()
                        .take_while(|b| **b != b'\n')
                        .count();
                    let span = self.take(length);
                    st.items.push(Item {
                        span,
                        role: Role::Plain,
                        kind: ItemKind::Comment,
                    });
                }
                b')' => {
                    if !self.close_paren(&mut st, until) {
                        break;
                    }
                }
                b'(' if self.open_paren(&mut st) => {}
                b'<' | b'>' if self.at(1) != Some(b'(') && self.numeric_glob().is_none() => {
                    if st.expect == Expect::Condition {
                        self.comparison(&mut st);
                    } else {
                        self.redirect(&mut st, 0);
                    }
                }
                _ => match self.descriptor() {
                    Some(fd) => self.redirect(&mut st, fd),
                    // `{a; }`: in this place zsh cuts the brace from the word.
                    None if c == b'{' && st.at_start() => {
                        let span = self.take(1);
                        let part = Part {
                            span,
                            kind: PartKind::Literal,
                        };
                        let word = Word {
                            span,
                            parts: vec![part],
                        };
                        st.finish(false);
                        let role = st.open(Block::Brace);
                        st.push(role, ItemKind::Word(word), span);
                    }
                    None => self.next_word(&mut st),
                },
            }
        }
        st.finish(false);
        let closed = st.blocks.is_empty()
            && !st.dangling
            && !open_here
            && st.here.is_empty()
            && st.target.is_none()
            && st.items.iter().all(|i| match &i.kind {
                ItemKind::Word(word) => word.closed(),
                ItemKind::Arith { closed, .. } => *closed,
                _ => true,
            });
        Script {
            items: st.items,
            commands: st.commands,
            span: Span::new(start, self.pos),
            closed,
        }
    }

    fn newline(&mut self, st: &mut State) {
        let span = self.take(1);
        st.target = None;
        let dangling = st.dangling;
        let role = match st.expect {
            Expect::Condition => Role::Condition,
            Expect::Elements | Expect::CaseIn | Expect::CasePattern | Expect::FunctionName => {
                Role::Operator
            }
            _ => {
                if !st.current.is_empty() {
                    st.finish(false);
                }
                st.expect = Expect::Command;
                Role::Operator
            }
        };
        st.push(role, ItemKind::Op(Op::End), span);
        // `ls |` and Enter: the line after it is still the same pipeline.
        st.dangling = dangling;
    }

    /// `;`, `&`, `|`, `&&`, `||`...
    fn operator(&mut self, st: &mut State, length: usize, op: Op) {
        let span = self.take(length);
        st.target = None;
        match st.expect {
            Expect::Condition if matches!(op, Op::And | Op::Or) => {
                st.push(Role::Condition, ItemKind::Op(op), span);
                return;
            }
            Expect::CasePattern if op == Op::Pipe => {
                st.push(Role::Operator, ItemKind::Op(op), span);
                return;
            }
            // `[[ a ; b`: the condition was never closed.
            Expect::Condition => st.blocks.retain(|b| *b != Block::Condition),
            _ => {}
        }
        // `; ; ls`, `| wc`: a sign with no command before it.
        let nothing = st.current.is_empty()
            && st.items.last().is_none_or(|i| {
                matches!(i.kind, ItemKind::Op(op) if op != Op::Close) && i.role != Role::Condition
            });
        st.finish(matches!(op, Op::Pipe | Op::PipeAll));
        st.expect = Expect::Command;
        let role = if nothing { Role::Stray } else { Role::Operator };
        st.push(role, ItemKind::Op(op), span);
        st.dangling = matches!(op, Op::Pipe | Op::PipeAll | Op::And | Op::Or);
    }

    fn case_end(&mut self, st: &mut State) {
        let span = self.take(2);
        st.target = None;
        st.finish(false);
        let inside = st.blocks.contains(&Block::Case);
        let (expect, role) = if inside {
            (Expect::CasePattern, Role::Operator)
        } else {
            (Expect::Command, Role::Stray)
        };
        st.expect = expect;
        st.push(role, ItemKind::Op(Op::CaseEnd), span);
    }

    /// `false` when the `)` closes the substitution this script is in.
    fn close_paren(&mut self, st: &mut State, until: Until) -> bool {
        st.target = None;
        if st.expect == Expect::CasePattern {
            let span = self.take(1);
            st.push(Role::Operator, ItemKind::Op(Op::Close), span);
            st.expect = Expect::Command;
            return true;
        }
        let open = st.blocks.iter().rposition(|b| {
            matches!(
                b,
                Block::Paren | Block::Elements(_) | Block::LoopParen | Block::ConditionParen
            )
        });
        let Some(open) = open else {
            if until == Until::Paren {
                return false;
            }
            st.finish(false);
            st.expect = Expect::Command;
            let span = self.take(1);
            st.push(Role::Stray, ItemKind::Op(Op::Close), span);
            return true;
        };
        let block = st.blocks[open];
        st.blocks.truncate(open);
        let span = self.take(1);
        let role = match block {
            Block::Elements(then) => {
                st.expect = then;
                Role::Operator
            }
            Block::ConditionParen => Role::Condition,
            _ => {
                st.finish(false);
                st.expect = Expect::Command;
                Role::Operator
            }
        };
        st.push(role, ItemKind::Op(Op::Close), span);
        true
    }

    /// `false` when the `(` starts a word (a glob group).
    fn open_paren(&mut self, st: &mut State) -> bool {
        if st.target.is_some() {
            return false;
        }
        let double = self.at(1) == Some(b'(');
        match st.expect {
            Expect::Command if st.prefix.as_ref().is_none_or(Running::of_the_shell) => {
                if double && let Some(end) = self.arith_end(self.pos + 2) {
                    self.arith_command(st, end);
                } else {
                    st.finish(false);
                    let span = self.take(1);
                    st.push(Role::Operator, ItemKind::Op(Op::Open), span);
                    st.blocks.push(Block::Paren);
                }
                true
            }
            Expect::LoopVar { .. } => {
                if double && let Some(end) = self.arith_end(self.pos + 2) {
                    self.arith_command(st, end);
                } else {
                    let span = self.take(1);
                    st.push(Role::Operator, ItemKind::Op(Op::Open), span);
                    st.blocks.push(Block::LoopParen);
                    st.expect = Expect::LoopWords;
                }
                true
            }
            // `name()`: what looked like a command was a function's name.
            Expect::Args | Expect::FunctionName if self.empty_parens() => {
                if st.expect == Expect::Args {
                    let Some(name) = st.current.name.filter(|_| st.current.args.is_empty()) else {
                        return false;
                    };
                    st.items[name].role = Role::FunctionName;
                    st.current = Command::default();
                    st.prefix = None;
                }
                let open = self.take(1);
                st.push(Role::Operator, ItemKind::Op(Op::Open), open);
                self.blanks();
                let close = self.take(1);
                st.push(Role::Operator, ItemKind::Op(Op::Close), close);
                st.expect = Expect::Command;
                true
            }
            Expect::CasePattern => {
                let span = self.take(1);
                st.push(Role::Operator, ItemKind::Op(Op::Open), span);
                true
            }
            // `[[ ( a || b ) ]]` groups; `[[ $x == (a|b) ]]` is a pattern.
            Expect::Condition => {
                let pattern = st
                    .items
                    .last()
                    .is_some_and(|i| matches!(i.span.of(self.src), "=" | "==" | "!=" | "=~"));
                if pattern {
                    return false;
                }
                let span = self.take(1);
                st.push(Role::Condition, ItemKind::Op(Op::Open), span);
                st.blocks.push(Block::ConditionParen);
                true
            }
            _ => false,
        }
    }

    fn arith_command(&mut self, st: &mut State, end: Arith) {
        let part = self.arith(2, end, 2);
        if let PartKind::Arith { inner, closed } = part.kind {
            st.push(Role::Plain, ItemKind::Arith { inner, closed }, part.span);
        }
        st.expect = Expect::Command;
    }

    /// `<` and `>` inside `[[ ]]` compare.
    fn comparison(&mut self, st: &mut State) {
        let span = self.take(1);
        let word = Word {
            span,
            parts: vec![Part {
                span,
                kind: PartKind::Literal,
            }],
        };
        st.push(Role::Condition, ItemKind::Word(word), span);
    }

    /// The length of the `2` in `2>file` or the `{fd}` in `{fd}>file`.
    fn descriptor(&self) -> Option<usize> {
        let rest = &self.b[self.pos..self.end];
        let length = if rest.first() == Some(&b'{') {
            let name = rest[1..]
                .iter()
                .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
                .count();
            if name == 0 || rest.get(name + 1) != Some(&b'}') {
                return None;
            }
            name + 2
        } else {
            // One digit, as in zsh: `echo 4444>f` writes 4444.
            usize::from(rest.first().is_some_and(u8::is_ascii_digit))
        };
        let sign = matches!(rest.get(length), Some(b'<' | b'>'));
        let substitution = rest.get(length + 1) == Some(&b'(');
        (length > 0 && sign && !substitution).then_some(length)
    }

    fn redirect(&mut self, st: &mut State, fd: usize) {
        const SIGNS: &[(&str, RedirectKind)] = &[
            ("<<<", RedirectKind::HereString),
            ("<<-", RedirectKind::HereDoc),
            ("<<", RedirectKind::HereDoc),
            ("<&", RedirectKind::Duplicate),
            ("<>", RedirectKind::ReadWrite),
            ("<", RedirectKind::Read),
            ("&>>|", RedirectKind::Both),
            ("&>>!", RedirectKind::Both),
            ("&>>", RedirectKind::Both),
            ("&>|", RedirectKind::Both),
            ("&>!", RedirectKind::Both),
            ("&>", RedirectKind::Both),
            (">>&|", RedirectKind::Both),
            (">>&", RedirectKind::Both),
            (">>|", RedirectKind::Append),
            (">>!", RedirectKind::Append),
            (">>", RedirectKind::Append),
            (">&|", RedirectKind::Both),
            (">&", RedirectKind::Duplicate),
            (">|", RedirectKind::Write),
            (">!", RedirectKind::Write),
            (">", RedirectKind::Write),
        ];
        let start = self.pos;
        let rest = &self.b[start + fd..self.end];
        let (sign, kind) = SIGNS
            .iter()
            .filter(|(sign, _)| rest.starts_with(sign.as_bytes()))
            // `<<(ls)` is `<` and `<(ls)`.
            .find(|(sign, _)| sign.len() == 1 || rest.get(sign.len()) != Some(&b'('))
            .copied()
            .unwrap_or((">", RedirectKind::Write));
        let span = self.take(fd + sign.len());
        st.target = Some(match kind {
            RedirectKind::HereDoc => Role::HereTag,
            RedirectKind::HereString => Role::HereString,
            _ => Role::RedirectTarget,
        });
        if kind == RedirectKind::HereDoc {
            st.here.push(HereDoc {
                tag: String::new(),
                tabs: sign == "<<-",
                quoted: false,
            });
        }
        if matches!(st.expect, Expect::Command | Expect::Args) {
            st.current.redirects.push(st.items.len());
        }
        let redirect = Redirect {
            kind,
            fd: Span::new(start, start + fd),
        };
        st.push(Role::Plain, ItemKind::Redirect(redirect), span);
    }

    /// Reads the lines of a here-document; `false` when its end is missing.
    fn here_doc(&mut self, st: &mut State, here: &HereDoc) -> bool {
        let start = self.pos;
        let mut closed = false;
        let mut body = Span::new(start, self.end);
        while self.pos < self.end && !closed {
            let line_end = self.b[self.pos..self.end]
                .iter()
                .position(|b| *b == b'\n')
                .map_or(self.end, |n| self.pos + n);
            let mut line = self.slice(self.pos, line_end);
            if here.tabs {
                line = line.trim_start_matches('\t');
            }
            closed = line == here.tag;
            if closed {
                body.end = self.pos;
            }
            // The newline after the closing line belongs to the script.
            self.pos = if closed {
                line_end
            } else {
                (line_end + 1).min(self.end)
            };
        }
        if self.pos > start {
            let inner = if here.quoted {
                Vec::new()
            } else {
                self.expansions(body)
            };
            st.items.push(Item {
                span: Span::new(start, self.pos),
                role: Role::Plain,
                kind: ItemKind::HereDoc {
                    closed,
                    body,
                    inner,
                },
            });
        }
        closed
    }

    fn next_word(&mut self, st: &mut State) {
        let assigns = st.target.is_none()
            && match st.expect {
                Expect::Command => st.prefix.as_ref().is_none_or(|p| p.spec.assigns),
                Expect::Args => st.declares,
                _ => false,
            };
        let word = self.word(Mode {
            paren: st.target.is_some() || st.expect != Expect::Command,
            assign: assigns,
        });
        let span = word.span;
        if span.is_empty() {
            // Nothing a word can start with: never loop on it.
            let next = self.slice(self.pos, self.end).chars().next();
            let span = self.take(next.map_or(1, char::len_utf8));
            st.push(Role::Stray, ItemKind::Op(Op::Open), span);
            return;
        }
        if let Some(role) = st.target.take() {
            if role == Role::HereTag
                && let Some(here) = st.here.last_mut()
            {
                here.tag = word.cook(self.src).text;
                here.quoted = !word.plain();
            }
            st.push(role, ItemKind::Word(word), span);
            return;
        }
        let role = self.role(st, &word, assigns);
        let index = st.items.len();
        let current = &mut st.current;
        match role {
            Role::Command => current.name = Some(index),
            Role::Arg => current.args.push(index),
            Role::Assign if st.expect == Expect::Args => current.args.push(index),
            Role::Assign => current.assigns.push(index),
            Role::Prefix => current.prefixes.push(Prefix {
                word: index,
                args: Vec::new(),
            }),
            Role::PrefixArg => {
                if let Some(prefix) = current.prefixes.last_mut() {
                    prefix.args.push(index);
                }
            }
            _ => {}
        }
        if role == Role::Command {
            st.prefix = None;
            st.expect = Expect::Args;
        }
        st.push(role, ItemKind::Word(word), span);
        if role == Role::Assign && self.peek() == Some(b'(') {
            let open = self.take(1);
            st.push(Role::Operator, ItemKind::Op(Op::Open), open);
            st.blocks.push(Block::Elements(st.expect));
            st.expect = Expect::Elements;
        }
    }

    /// The role of a word where the script stands, moving it forward.
    fn role(&self, st: &mut State, word: &Word, assigns: bool) -> Role {
        let raw = word.span.of(self.src);
        match st.expect {
            Expect::Command => {
                if st.at_start()
                    && word.plain()
                    && let Some(role) = self.reserved(st, raw)
                {
                    return role;
                }
                let text = word.cook(self.src).text;
                let assigns = assigns && assignment(raw).is_some();
                if let Some(running) = &mut st.prefix
                    && let Some(role) = running.takes(&text, assigns)
                {
                    return role;
                }
                if assigns {
                    return Role::Assign;
                }
                if let Some(spec) = self.prefix(&text) {
                    st.prefix = Some(Running {
                        spec,
                        owed: false,
                        words: spec.words,
                        options: true,
                    });
                    return Role::Prefix;
                }
                st.declares = prefix::declares(&text);
                Role::Command
            }
            Expect::Args => {
                // `{ echo a }`: zsh closes the group without a `;`.
                if raw == "}" && st.blocks.last() == Some(&Block::Brace) {
                    st.blocks.pop();
                    st.finish(false);
                    st.expect = Expect::Command;
                    Role::Reserved
                } else if assigns && assignment(raw).is_some() {
                    Role::Assign
                } else {
                    Role::Arg
                }
            }
            Expect::LoopVar { seen } => {
                if seen && raw == "in" {
                    st.expect = Expect::LoopWords;
                    return Role::Reserved;
                }
                st.expect = Expect::LoopVar { seen: true };
                Role::LoopVar
            }
            Expect::LoopWords => Role::LoopWord,
            Expect::CaseWord => {
                st.expect = Expect::CaseIn;
                Role::CaseWord
            }
            Expect::CaseIn if matches!(raw, "in" | "{") => {
                st.expect = Expect::CasePattern;
                Role::Reserved
            }
            Expect::CaseIn => Role::CaseWord,
            Expect::CasePattern if raw == "esac" => {
                st.expect = Expect::Command;
                st.close(Block::Case)
            }
            Expect::CasePattern => Role::CasePattern,
            Expect::Condition if raw == "]]" => {
                st.expect = Expect::Command;
                st.close(Block::Condition)
            }
            Expect::Condition => Role::Condition,
            Expect::FunctionName if raw == "{" => {
                st.blocks.push(Block::Brace);
                st.expect = Expect::Command;
                Role::Reserved
            }
            Expect::FunctionName => Role::FunctionName,
            Expect::Count => {
                st.expect = Expect::Command;
                Role::Count
            }
            Expect::Elements => Role::Element,
        }
    }

    fn reserved(&self, st: &mut State, raw: &str) -> Option<Role> {
        let role = match raw {
            "then" | "else" | "elif" | "!" => Role::Reserved,
            "if" => st.open(Block::If),
            "while" | "until" => st.open(Block::Loop),
            // `repeat 3; do`: the loop starts here.
            "do" if !st.blocks.contains(&Block::Loop) => st.open(Block::Loop),
            "do" => Role::Reserved,
            "fi" => st.close(Block::If),
            "done" | "end" => st.close(Block::Loop),
            "esac" => st.close(Block::Case),
            "}" => st.close(Block::Brace),
            "always" if st.items.last().is_some_and(|i| i.span.of(self.src) == "}") => {
                Role::Reserved
            }
            "for" | "foreach" | "select" => {
                st.expect = Expect::LoopVar { seen: false };
                st.open(Block::Loop)
            }
            "case" => {
                st.expect = Expect::CaseWord;
                st.open(Block::Case)
            }
            "[[" => {
                st.expect = Expect::Condition;
                st.open(Block::Condition)
            }
            "repeat" => {
                st.expect = Expect::Count;
                Role::Reserved
            }
            "function" => {
                st.expect = Expect::FunctionName;
                Role::Reserved
            }
            _ => return None,
        };
        // `time {`: the prefix has found what it runs.
        st.finish(false);
        Some(role)
    }

    /// The prefix a command word is, by itself or through an alias.
    fn prefix(&self, name: &str) -> Option<&'static PrefixSpec> {
        let Some(value) = self.aliases.alias(name) else {
            return prefix::find(name);
        };
        // `alias s='sudo -E'` is a prefix; `alias up='sudo pacman -Syu'` not.
        let mut words = value.split_ascii_whitespace();
        let spec = prefix::find(words.next()?)?;
        let mut owed = false;
        for word in words {
            if owed {
                owed = false;
            } else if word.starts_with('-') {
                owed = spec.valued.contains(&word);
            } else {
                return None;
            }
        }
        Some(spec)
    }
}

impl Running {
    /// `time` and its kin can be followed by `{`, `(` or `if`; `sudo` cannot.
    fn of_the_shell(&self) -> bool {
        matches!(self.spec.name, "time" | "coproc" | "nocorrect")
            && self.words == self.spec.words
            && !self.owed
    }

    /// The role of a word that is still the prefix's own, `None` when it is
    /// the command.
    fn takes(&mut self, text: &str, assigns: bool) -> Option<Role> {
        if self.owed {
            self.owed = false;
            return Some(Role::PrefixArg);
        }
        if self.options && text.len() > 1 && text.starts_with('-') {
            if text == "--" {
                self.options = false;
            }
            self.owed = self.spec.valued.contains(&text);
            return Some(Role::PrefixArg);
        }
        if assigns {
            return Some(Role::Assign);
        }
        if self.words > 0 {
            self.words -= 1;
            self.options = false;
            return Some(Role::PrefixArg);
        }
        None
    }
}

impl State {
    fn push(&mut self, role: Role, kind: ItemKind, span: Span) {
        self.dangling = false;
        self.items.push(Item { span, role, kind });
        if !self.current.is_empty() {
            if self.current.span == Span::default() {
                self.current.span = span;
            }
            self.current.span.end = span.end;
        }
    }

    /// Where a reserved word is one.
    fn at_start(&self) -> bool {
        self.expect == Expect::Command
            && self.target.is_none()
            && (self.current.is_empty() || self.prefix.as_ref().is_some_and(Running::of_the_shell))
    }

    /// The simple command is over.
    fn finish(&mut self, piped_out: bool) {
        let mut command = std::mem::take(&mut self.current);
        self.prefix = None;
        self.declares = false;
        let piped_in = std::mem::replace(&mut self.piped, piped_out);
        if command.is_empty() {
            // `a | ( b )`: what comes first inside still reads the pipe.
            self.piped |= piped_in;
            return;
        }
        command.piped_in = piped_in;
        command.piped_out = piped_out;
        self.commands.push(command);
    }

    fn open(&mut self, block: Block) -> Role {
        self.blocks.push(block);
        Role::Reserved
    }

    fn close(&mut self, block: Block) -> Role {
        match self.blocks.iter().rposition(|b| *b == block) {
            Some(at) => {
                self.blocks.truncate(at);
                Role::Reserved
            }
            None => Role::Stray,
        }
    }
}

impl Command {
    pub fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.assigns.is_empty()
            && self.prefixes.is_empty()
            && self.redirects.is_empty()
    }
}
