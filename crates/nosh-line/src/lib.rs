//! Reads a zsh command line the way zsh would, as it is being typed.
//!
//! [`parse`] never fails: an open quote, a missing `fi` or a stray `)` give a
//! [`Script`] too, with what is open or stray said in it. Every position is a
//! byte offset in the line that came in, also inside `$(...)`.
//!
//! - [`Script::items`]: the words, operators, redirections and comments in
//!   the order they were typed, each with the [`Role`] it plays.
//! - [`Script::commands`]: the simple commands, with their assignments,
//!   prefixes (`sudo -u root`), name, arguments and redirections.
//! - [`Word::parts`]: quotes, escapes, expansions and globs inside a word.
//!   `$(...)`, backquotes and `<(...)` hold a whole [`Script`] of their own.
//! - [`Word::cook`]: the text the program would get, with a way back to the
//!   source.
//! - [`cursor::at`]: which command and which word the cursor is in.

pub mod cook;
pub mod cursor;
pub mod expand;
mod parser;
pub mod prefix;

pub use cook::{Cooked, HOLE};
pub use parser::{parse, parse_with};

/// A piece of the line, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    pub fn len(self) -> usize {
        self.end - self.start
    }

    pub fn is_empty(self) -> bool {
        self.start == self.end
    }

    /// Whether the cursor touches it: inside, or right at either end.
    pub fn touches(self, at: usize) -> bool {
        (self.start..=self.end).contains(&at)
    }

    pub fn of(self, src: &str) -> &str {
        src.get(self.start..self.end).unwrap_or_default()
    }
}

/// The shell options that change how a line reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// `interactive_comments`: `#` starts a comment.
    pub comments: bool,
    /// `bang_hist`: `!!`, `!$` are the history.
    pub history: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            comments: true,
            history: true,
        }
    }
}

/// How the reader learns that a word is an alias (`alias s=sudo`).
pub trait Aliases {
    fn alias(&self, name: &str) -> Option<&str>;
}

/// No aliases.
pub struct NoAliases;

impl Aliases for NoAliases {
    fn alias(&self, _: &str) -> Option<&str> {
        None
    }
}

impl Aliases for std::collections::HashMap<String, String> {
    fn alias(&self, name: &str) -> Option<&str> {
        self.get(name).map(String::as_str)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Script {
    pub items: Vec<Item>,
    pub commands: Vec<Command>,
    pub span: Span,
    /// Nothing was left open: no quote, bracket, `if` or here-document.
    pub closed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub span: Span,
    pub role: Role,
    pub kind: ItemKind,
}

impl Item {
    pub fn word(&self) -> Option<&Word> {
        match &self.kind {
            ItemKind::Word(word) => Some(word),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemKind {
    Word(Word),
    Op(Op),
    Redirect(Redirect),
    Comment,
    /// The lines of a here-document, its closing line included.
    HereDoc {
        closed: bool,
        /// Without the closing line.
        body: Span,
        /// The expansions inside; none when the tag was quoted.
        inner: Vec<Part>,
    },
    /// `(( ... ))` as a command, with the expansions inside.
    Arith {
        inner: Vec<Part>,
        closed: bool,
    },
}

/// What an item is doing where it stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The name of the command that runs.
    Command,
    /// `sudo`, `env`, `time`, `proxychains`: runs the command that follows.
    Prefix,
    /// An option or value of a prefix: the `-u root` of `sudo -u root id`.
    PrefixArg,
    Arg,
    /// `NAME=value` before a command, or after `export`, `local`, `env`...
    Assign,
    /// A value inside `name=( ... )`.
    Element,
    /// `if`, `then`, `for`, `in`, `{`, `[[`, `!`...
    Reserved,
    RedirectTarget,
    /// The word after `<<`.
    HereTag,
    /// The word after `<<<`.
    HereString,
    /// The variable of a `for` or a `select`.
    LoopVar,
    /// What a `for` goes through.
    LoopWord,
    CaseWord,
    CasePattern,
    FunctionName,
    /// Anything between `[[` and `]]`.
    Condition,
    /// The number of a `repeat`.
    Count,
    /// `;`, `&&`, `|`, a newline, a bracket that is where it belongs.
    Operator,
    /// A `)` or `;;` with nothing to close.
    Stray,
    /// A redirection sign, a comment, a here-document, `(( ))`.
    Plain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// `;` or a newline.
    End,
    /// `;;`, `;&`, `;|`
    CaseEnd,
    Pipe,
    /// `|&`
    PipeAll,
    And,
    Or,
    /// `&`, `&!`, `&|`
    Background,
    Open,
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Redirect {
    pub kind: RedirectKind,
    /// The part before the sign: the `2` of `2>`, the `{fd}` of `{fd}>`.
    pub fd: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedirectKind {
    Read,
    Write,
    Append,
    ReadWrite,
    /// `>&`, `<&`: the target is a descriptor or `-`, else a file.
    Duplicate,
    /// `&>`, `&>>`
    Both,
    HereDoc,
    HereString,
}

/// A simple command. The numbers are positions in [`Script::items`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Command {
    pub span: Span,
    pub assigns: Vec<usize>,
    pub prefixes: Vec<Prefix>,
    /// Missing while only assignments, prefixes or redirections are there.
    pub name: Option<usize>,
    pub args: Vec<usize>,
    /// The redirection signs; the target of each is the item after it.
    pub redirects: Vec<usize>,
    pub piped_in: bool,
    pub piped_out: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prefix {
    pub word: usize,
    pub args: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Word {
    pub span: Span,
    pub parts: Vec<Part>,
}

impl Word {
    /// No quote, bracket or substitution is open.
    pub fn closed(&self) -> bool {
        self.parts.iter().all(Part::closed)
    }

    /// Plain text: nothing quoted, escaped or expanded.
    pub fn plain(&self) -> bool {
        self.parts.iter().all(|p| p.kind == PartKind::Literal)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub span: Span,
    pub kind: PartKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartKind {
    Literal,
    /// A backslash and what it protects.
    Escape,
    /// `'...'`
    Single {
        closed: bool,
    },
    /// `$'...'`
    Dollar {
        closed: bool,
    },
    /// `"..."`, with its text, escapes and expansions.
    Double {
        parts: Vec<Part>,
        closed: bool,
    },
    /// `$name`, `$1`, `$?`, `${name...}`
    Param {
        name: Span,
        braced: bool,
        closed: bool,
        /// Expansions inside the braces.
        inner: Vec<Part>,
    },
    /// `$(...)`, `` `...` ``, `<(...)`, `>(...)`, `=(...)`
    Subst {
        kind: Subst,
        script: Box<Script>,
        closed: bool,
    },
    /// `$((...))`, `$[...]`
    Arith {
        inner: Vec<Part>,
        closed: bool,
    },
    /// `*`, `?`, `[a-z]`, `<1-9>`, and the brackets and bars of `(a|b)`
    Glob,
    /// `~`, `~user`
    Tilde,
    /// The braces, commas and dots of `{a,b}` and `{1..9}`
    Brace,
    /// `!!`, `!$`, `!nmap`
    History,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subst {
    Command,
    Backquote,
    In,
    Out,
    File,
}

impl Part {
    pub fn closed(&self) -> bool {
        match &self.kind {
            PartKind::Single { closed } | PartKind::Dollar { closed } => *closed,
            PartKind::Double { parts, closed } => *closed && parts.iter().all(Self::closed),
            PartKind::Param { closed, inner, .. } | PartKind::Arith { closed, inner } => {
                *closed && inner.iter().all(Self::closed)
            }
            PartKind::Subst { closed, script, .. } => *closed && script.closed,
            // A lone backslash at the end waits for what it protects.
            PartKind::Escape => self.span.len() > 1,
            _ => true,
        }
    }

    /// The value is only known when the line runs.
    pub fn dynamic(&self) -> bool {
        matches!(
            self.kind,
            PartKind::Param { .. }
                | PartKind::Subst { .. }
                | PartKind::Arith { .. }
                | PartKind::History
        )
    }
}
