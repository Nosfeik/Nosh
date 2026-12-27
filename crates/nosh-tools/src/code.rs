//! Tells apart the parts of a file well enough to see how it starts, without
//! running `bat`: comments, strings, numbers, the words of the language and
//! what is called. A line at a time, and what stays open goes on in the next.

use crate::wear::Role;
use std::path::Path;

/// A family of files that are read the same way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Shell,
    Python,
    /// `//` and `/* */`: C, Rust, Go, Java, Kotlin, JavaScript, PHP...
    Braces,
    Json,
    Yaml,
    /// Also TOML.
    Ini,
    /// HTML and XML.
    Tags,
    Markdown,
    /// Nothing to tell apart.
    Text,
}

const ENDS: &[(Lang, &[&str])] = &[
    (
        Lang::Shell,
        &["sh", "bash", "zsh", "ksh", "env", "bashrc", "zshrc"],
    ),
    (Lang::Python, &["py", "pyw", "rb", "pl"]),
    (
        Lang::Braces,
        &[
            "c", "h", "cpp", "hpp", "cs", "rs", "go", "java", "kt", "js", "mjs", "ts", "jsx",
            "tsx", "php", "swift", "smali", "css", "scss", "gradle",
        ],
    ),
    (Lang::Json, &["json", "jsonl", "har"]),
    (Lang::Yaml, &["yaml", "yml"]),
    (
        Lang::Ini,
        &[
            "ini",
            "toml",
            "conf",
            "cfg",
            "properties",
            "service",
            "desktop",
        ],
    ),
    (
        Lang::Tags,
        &["html", "htm", "xml", "svg", "xhtml", "plist", "nessus"],
    ),
    (Lang::Markdown, &["md", "markdown"]),
];

const SHELL: &[&str] = &[
    "if", "then", "elif", "else", "fi", "for", "in", "do", "done", "while", "until", "case",
    "esac", "function", "select", "time",
];
const PYTHON: &[&str] = &[
    "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif",
    "else", "end", "except", "finally", "for", "from", "global", "if", "import", "in", "is",
    "lambda", "module", "nonlocal", "not", "or", "pass", "raise", "require", "return", "sub",
    "try", "unless", "use", "while", "with", "yield",
];
const BRACES: &[&str] = &[
    "abstract",
    "as",
    "async",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "default",
    "defer",
    "do",
    "echo",
    "else",
    "enum",
    "export",
    "extends",
    "extern",
    "final",
    "finally",
    "fn",
    "for",
    "func",
    "function",
    "go",
    "if",
    "impl",
    "implements",
    "import",
    "in",
    "include",
    "instanceof",
    "interface",
    "let",
    "loop",
    "match",
    "mod",
    "move",
    "mut",
    "namespace",
    "new",
    "object",
    "override",
    "package",
    "private",
    "protected",
    "pub",
    "public",
    "ref",
    "require",
    "return",
    "sizeof",
    "static",
    "struct",
    "super",
    "switch",
    "throw",
    "throws",
    "trait",
    "try",
    "type",
    "typedef",
    "typeof",
    "union",
    "unsafe",
    "use",
    "using",
    "val",
    "var",
    "void",
    "where",
    "while",
];
const VALUES: &[&str] = &[
    "true",
    "false",
    "null",
    "none",
    "nil",
    "True",
    "False",
    "None",
    "undefined",
    "NULL",
];

impl Lang {
    /// By its name, and if that says nothing by its first line.
    pub fn of(path: &Path, start: &str) -> Self {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let end = name.rsplit_once('.').map_or(name, |n| n.1).to_lowercase();
        if let Some((lang, _)) = ENDS.iter().find(|e| e.1.contains(&end.as_str())) {
            return *lang;
        }
        let first = start.lines().next().unwrap_or("");
        let runs =
            |names: &[&str]| first.starts_with("#!") && names.iter().any(|n| first.contains(n));
        if runs(&["python", "ruby", "perl"]) {
            Self::Python
        } else if runs(&["sh"]) {
            Self::Shell
        } else if first.starts_with("<?xml") || first.starts_with("<!DOCTYPE") {
            Self::Tags
        } else {
            Self::Text
        }
    }
}

/// What was left open at the end of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Open {
    No,
    /// Inside a string that ends with this; three times, when `true`.
    Quote(char, bool),
    Comment(&'static str),
}

/// The lines of a file, in pieces with their role.
pub fn paint(lang: Lang, text: &str) -> Vec<Vec<(Role, String)>> {
    let mut open = Open::No;
    text.lines()
        .map(|line| {
            let mut pen = Pen {
                chars: line.chars().collect(),
                at: 0,
                out: Vec::new(),
            };
            open = pen.line(lang, open);
            pen.out
        })
        .collect()
}

struct Pen {
    chars: Vec<char>,
    at: usize,
    out: Vec<(Role, String)>,
}

/// A letter of a word of the shell, without quotes.
fn bare(c: char) -> bool {
    !c.is_whitespace() && !"|;&()<>\"'$`=\\".contains(c)
}

fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Pen {
    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.at + ahead).copied()
    }

    fn starts(&self, text: &str) -> bool {
        text.chars()
            .enumerate()
            .all(|(n, c)| self.peek(n) == Some(c))
    }

    /// The next letters go with a role.
    fn take(&mut self, role: Role, many: usize) {
        let end = (self.at + many).min(self.chars.len());
        for c in &self.chars[self.at..end] {
            match self.out.last_mut() {
                Some((last, text)) if *last == role => text.push(*c),
                _ => self.out.push((role, c.to_string())),
            }
        }
        self.at = end;
    }

    fn rest(&mut self, role: Role) {
        self.take(role, self.chars.len());
    }

    /// How many letters from here are like that.
    fn run(&self, like: impl Fn(char) -> bool) -> usize {
        self.chars[self.at..]
            .iter()
            .take_while(|c| like(**c))
            .count()
    }

    fn text_of(&self, many: usize) -> String {
        self.chars[self.at..(self.at + many).min(self.chars.len())]
            .iter()
            .collect()
    }

    /// The first thing after some letters that is not a blank.
    fn after(&self, many: usize) -> Option<char> {
        let rest = self.chars.get(self.at + many..)?;
        rest.iter().find(|c| !c.is_whitespace()).copied()
    }

    fn line(&mut self, lang: Lang, open: Open) -> Open {
        let mut open = open;
        // In a shell, the next word is what runs.
        let mut runs = true;
        if open == Open::No {
            match lang {
                Lang::Text => self.rest(Role::Text),
                Lang::Markdown => self.markdown(),
                Lang::Yaml | Lang::Ini => self.key(lang),
                _ => {}
            }
        }
        while let Some(c) = self.peek(0) {
            match open {
                Open::Comment(end) => {
                    if self.starts(end) {
                        self.take(Role::Comment, end.len());
                        open = Open::No;
                    } else {
                        self.take(Role::Comment, 1);
                    }
                    continue;
                }
                Open::Quote(quote, triple) => {
                    open = self.inside(lang, quote, triple);
                    continue;
                }
                Open::No => {}
            }
            if c.is_whitespace() {
                self.take(Role::Text, 1);
                continue;
            }
            let before = self.at.checked_sub(1).map(|at| self.chars[at]);
            let fresh = before.is_none_or(char::is_whitespace);
            let hash = match lang {
                Lang::Shell | Lang::Yaml => fresh,
                Lang::Python | Lang::Ini => true,
                Lang::Braces => self.starts("#!"),
                _ => false,
            };
            if (c == '#' && hash)
                || (c == ';' && lang == Lang::Ini && self.out.is_empty())
                || (lang == Lang::Braces && self.starts("//"))
            {
                self.rest(Role::Comment);
                break;
            }
            if lang == Lang::Braces && self.starts("/*") {
                self.take(Role::Comment, 2);
                open = Open::Comment("*/");
                continue;
            }
            if lang == Lang::Tags {
                open = self.tag();
                continue;
            }
            if matches!(c, '"' | '\'') || (c == '`' && lang == Lang::Braces) {
                let triple =
                    lang == Lang::Python && self.peek(1) == Some(c) && self.peek(2) == Some(c);
                if lang == Lang::Json && self.is_key() {
                    self.quoted(Role::Key);
                    continue;
                }
                // `'a`, a lifetime of Rust; `don't`.
                if c == '\'' && lang == Lang::Braces && !self.chars[self.at + 1..].contains(&'\'') {
                    self.take(Role::Text, 1);
                    continue;
                }
                self.take(Role::String, if triple { 3 } else { 1 });
                open = Open::Quote(c, triple);
                runs = false;
                continue;
            }
            match lang {
                Lang::Shell => runs = self.shell(c, fresh, runs),
                _ => self.code(lang, c),
            }
        }
        match open {
            // Only some strings go on in the next line.
            Open::Quote(quote, false) if lang != Lang::Shell && quote != '`' => Open::No,
            open => open,
        }
    }

    /// Whether the string from here is followed by a colon.
    fn is_key(&self) -> bool {
        let mut at = self.at + 1;
        while let Some(c) = self.chars.get(at) {
            match c {
                '\\' => at += 1,
                '"' => {
                    return self.chars[at + 1..].iter().find(|c| !c.is_whitespace()) == Some(&':');
                }
                _ => {}
            }
            at += 1;
        }
        false
    }

    /// A whole string, with one role.
    fn quoted(&mut self, role: Role) {
        let quote = self.peek(0);
        self.take(role, 1);
        while let Some(c) = self.peek(0) {
            self.take(role, if c == '\\' { 2 } else { 1 });
            if Some(c) == quote {
                break;
            }
        }
    }

    /// A step inside a string: its end, an escape, a variable, a letter.
    fn inside(&mut self, lang: Lang, quote: char, triple: bool) -> Open {
        let open = Open::Quote(quote, triple);
        let Some(c) = self.peek(0) else { return open };
        if c == quote {
            let whole = !triple || (self.peek(1) == Some(quote) && self.peek(2) == Some(quote));
            self.take(Role::String, if triple && whole { 3 } else { 1 });
            return if whole { Open::No } else { open };
        }
        let raw = lang == Lang::Shell && quote == '\'';
        if c == '\\' && !raw {
            self.take(Role::Escape, 2);
        } else if c == '$' && lang == Lang::Shell && !raw {
            self.variable();
        } else {
            self.take(Role::String, 1);
        }
        open
    }

    /// `$port`, `${1:-something}`, and `$(` alone.
    fn variable(&mut self) {
        match self.peek(1) {
            Some('{') => {
                self.take(Role::Variable, 1);
                self.take(Role::Sign, 1);
                self.take(Role::Variable, self.run(word));
                self.take(Role::Sign, self.run(|c| ":-+=?#%/".contains(c)));
                self.take(Role::String, self.run(|c| c != '}'));
                self.take(Role::Sign, 1);
            }
            Some('(') => self.take(Role::Sign, 2),
            Some(c) if word(c) => {
                self.take(Role::Variable, 1);
                self.take(Role::Variable, self.run(word));
            }
            Some('@' | '*' | '#' | '?' | '$' | '!') => self.take(Role::Variable, 2),
            _ => self.take(Role::Text, 1),
        }
    }

    /// A step of a command line; says whether what comes after it runs.
    fn shell(&mut self, c: char, fresh: bool, runs: bool) -> bool {
        match c {
            '$' => {
                let opens = self.peek(1) == Some('(');
                self.variable();
                return opens;
            }
            '\\' => self.take(Role::Escape, 2),
            '|' | ';' | '&' | '(' | ')' | '<' | '>' | '{' | '}' => {
                self.take(Role::Sign, 1);
                return matches!(c, '|' | ';' | '&' | '(' | '{');
            }
            '-' if fresh => {
                let wide = self.run(|c| word(c) || c == '-');
                self.take(Role::Key, wide);
                if self.peek(0) == Some('=') {
                    self.take(Role::Sign, 1);
                }
            }
            _ => {
                let wide = self.run(bare);
                let text = self.text_of(wide);
                if runs && SHELL.contains(&text.as_str()) {
                    self.take(Role::Keyword, wide);
                    return !matches!(text.as_str(), "for" | "case" | "select" | "function");
                }
                if text == "in" && self.out.iter().any(|p| p.0 == Role::Keyword) {
                    self.take(Role::Keyword, wide);
                    return false;
                }
                // `name=`, only before what runs.
                if runs && self.peek(wide) == Some('=') {
                    self.take(Role::Variable, wide);
                    self.take(Role::Sign, 1);
                    let value = self.run(bare);
                    self.take(Role::String, value);
                    // What comes after `x=1` runs.
                    return true;
                }
                let role = if runs && wide > 0 {
                    Role::Command
                } else {
                    Role::Text
                };
                self.take(role, wide.max(1));
            }
        }
        false
    }

    fn code(&mut self, lang: Lang, c: char) {
        if c.is_ascii_digit() {
            let wide = self.run(|c| word(c) || c == '.');
            self.take(Role::Number, wide);
        } else if word(c) {
            let wide = self.run(word);
            let text = self.text_of(wide);
            let words: &[&str] = match lang {
                Lang::Python => PYTHON,
                Lang::Braces => BRACES,
                _ => &[],
            };
            let role = if words.contains(&text.as_str()) {
                Role::Keyword
            } else if VALUES.contains(&text.as_str()) {
                Role::Number
            } else if words.is_empty() {
                // The value of a key.
                if lang == Lang::Yaml || lang == Lang::Ini {
                    self.take(Role::String, self.run(|c| c != '#' && !"[]{},".contains(c)));
                    return;
                }
                Role::Text
            } else if self.after(wide) == Some('(') {
                Role::Command
            } else if c.is_uppercase() && text.chars().any(char::is_lowercase) {
                Role::Type
            } else {
                Role::Text
            };
            self.take(role, wide);
        } else if lang == Lang::Python && c == '@' {
            self.take(
                Role::Command,
                1 + self.chars[self.at + 1..]
                    .iter()
                    .take_while(|c| word(**c))
                    .count(),
            );
        } else if matches!(lang, Lang::Python | Lang::Braces) && "=+-*/%<>!&|^~?:".contains(c) {
            self.take(Role::Sign, 1);
        } else if "{}[](),;.:".contains(c) {
            self.take(Role::Mark, 1);
        } else {
            self.take(Role::Text, 1);
        }
    }

    /// `<a href="x">`, `<!-- -->`, and the text between them.
    fn tag(&mut self) -> Open {
        if self.starts("<!--") {
            self.take(Role::Comment, 4);
            return Open::Comment("-->");
        }
        if self.peek(0) != Some('<') {
            self.take(Role::Text, self.run(|c| c != '<').max(1));
            return Open::No;
        }
        self.take(
            Role::Text,
            1 + usize::from(matches!(self.peek(1), Some('/' | '?' | '!'))),
        );
        self.take(Role::Command, self.run(|c| word(c) || "-:".contains(c)));
        while let Some(c) = self.peek(0) {
            match c {
                '>' => {
                    self.take(Role::Text, 1);
                    break;
                }
                '"' | '\'' => self.quoted(Role::String),
                c if word(c) => self.take(Role::Key, self.run(|c| word(c) || "-:".contains(c))),
                _ => self.take(Role::Text, 1),
            }
        }
        Open::No
    }

    /// `key:` or `key =` at the start of a line, and `[section]`.
    fn key(&mut self, lang: Lang) {
        let blank = self.run(char::is_whitespace);
        self.take(Role::Text, blank);
        if lang == Lang::Yaml {
            while self.starts("- ") {
                self.take(Role::Text, 2);
            }
        }
        if lang == Lang::Ini && self.peek(0) == Some('[') {
            let inside = self.run(|c| c != ']');
            self.take(Role::Text, self.run(|c| c == '['));
            self.take(Role::Command, inside.saturating_sub(1));
            return;
        }
        let sign = if lang == Lang::Yaml { ':' } else { '=' };
        let wide = self.run(|c| c != sign && c != '#');
        if self.peek(wide) == Some(sign) {
            self.take(Role::Key, self.text_of(wide).trim_end().chars().count());
        }
    }

    fn markdown(&mut self) {
        if self.peek(0) == Some('#') {
            self.rest(Role::Command);
        } else if self.peek(0) == Some('>') || self.starts("---") {
            self.rest(Role::Comment);
        }
        while let Some(c) = self.peek(0) {
            if c == '`' {
                self.quoted(Role::String);
            } else {
                self.take(Role::Text, 1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roles(lang: Lang, text: &str) -> Vec<(Role, String)> {
        let lines = paint(lang, text);
        let all = lines.into_iter().flatten();
        all.filter(|p| !p.1.trim().is_empty()).collect()
    }

    fn role(lang: Lang, text: &str, piece: &str) -> Role {
        let all = roles(lang, text);
        let found = all.iter().find(|p| p.1.trim() == piece);
        found.unwrap_or_else(|| panic!("{piece} in {all:?}")).0
    }

    #[test]
    fn a_command_line() {
        let line = "for p in 22 80; do grep -q \"$p\" \"$f\" | nmap -sV --open x; done # fin";
        for (piece, want) in [
            ("for", Role::Keyword),
            ("in", Role::Keyword),
            ("do", Role::Keyword),
            ("grep", Role::Command),
            ("-q", Role::Key),
            ("$p", Role::Variable),
            ("nmap", Role::Command),
            ("--open", Role::Key),
            ("# fin", Role::Comment),
        ] {
            assert_eq!(role(Lang::Shell, line, piece), want, "{piece}");
        }
        assert_eq!(role(Lang::Shell, "x=1 y", "x"), Role::Variable);
        assert_eq!(role(Lang::Shell, "x=1 y", "1"), Role::String);
        assert_eq!(role(Lang::Shell, "x=1 y", "y"), Role::Command);
    }

    #[test]
    fn strings_and_comments_go_on() {
        let lines = paint(Lang::Shell, "echo 'a\nb' c");
        assert_eq!(lines[1][0], (Role::String, "b'".to_owned()));
        let lines = paint(Lang::Python, "x = \"\"\"a\nfor\n\"\"\"\nfor");
        assert_eq!(lines[1], [(Role::String, "for".to_owned())]);
        assert_eq!(lines[3], [(Role::Keyword, "for".to_owned())]);
        let lines = paint(Lang::Braces, "/* a\n if */ if");
        assert_eq!(lines[1][0].0, Role::Comment);
        assert_eq!(lines[1].last().unwrap().0, Role::Keyword);
    }

    #[test]
    fn a_key_is_not_its_value() {
        let json = r#"{"a\"b": "c", "n": [1.5, true, null]}"#;
        assert_eq!(role(Lang::Json, json, r#""a\"b""#), Role::Key);
        assert_eq!(role(Lang::Json, json, "\"c\""), Role::String);
        assert_eq!(role(Lang::Json, json, "1.5"), Role::Number);
        assert_eq!(role(Lang::Json, json, "null"), Role::Number);
        assert_eq!(role(Lang::Yaml, "  - name: web # x", "name"), Role::Key);
        assert_eq!(role(Lang::Ini, "[a]\nport = 8080", "port"), Role::Key);
        assert_eq!(role(Lang::Tags, "<a href=\"x\">y</a>", "href"), Role::Key);
    }

    #[test]
    fn nothing_is_lost_and_nothing_breaks() {
        let odd = "\"\\\n'\n${\n$(\n<\n<!--\n[\n#\n`\n@\n- - \n\u{1f600}é='\n\\";
        for lang in [
            Lang::Shell,
            Lang::Python,
            Lang::Braces,
            Lang::Json,
            Lang::Yaml,
            Lang::Ini,
            Lang::Tags,
            Lang::Markdown,
            Lang::Text,
        ] {
            let lines = paint(lang, odd);
            let back: Vec<String> = lines
                .iter()
                .map(|l| l.iter().map(|p| p.1.as_str()).collect())
                .collect();
            assert_eq!(back, odd.lines().collect::<Vec<_>>(), "{lang:?}");
        }
    }

    #[test]
    fn a_file_without_an_end_says_what_it_is() {
        let of = |name: &str, start: &str| Lang::of(Path::new(name), start);
        assert_eq!(of("run", "#!/usr/bin/env bash\n"), Lang::Shell);
        assert_eq!(of("run", "#!/usr/bin/python3\n"), Lang::Python);
        assert_eq!(of(".zshrc", ""), Lang::Shell);
        assert_eq!(of("A.JSON", ""), Lang::Json);
        assert_eq!(of("rockyou.txt", "123456\n"), Lang::Text);
    }
}
