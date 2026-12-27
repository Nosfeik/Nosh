//! The settings of a powerlevel10k configuration, read as text. It is a zsh
//! script, and nothing of it is run: what is taken are the assignments one
//! can see, with their quotes, their braces (`POWERLEVEL9K_{LEFT,RIGHT}_X`)
//! and the variables the same file gave a value before. What is inside of a
//! function is not a setting.

use std::collections::{BTreeMap, BTreeSet};
use std::iter::Peekable;
use std::str::Chars;

const PREFIX: &str = "POWERLEVEL9K_";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Old {
    /// Without the prefix.
    values: BTreeMap<String, String>,
    lists: BTreeMap<String, Vec<String>>,
    /// The segments somebody wrote: `prompt_NAME`.
    pub own: BTreeSet<String>,
}

impl Old {
    pub fn read(text: &str) -> Self {
        let mut old = Self::default();
        let mut scanner = Scanner {
            chars: text.chars().peekable(),
            locals: BTreeMap::new(),
        };
        // The last three pieces, to know a function when it starts.
        let mut before: [Piece; 3] = [Piece::End, Piece::End, Piece::End];
        // How many braces are open in the function that is being skipped.
        let mut inside = 0usize;
        while let Some(piece) = scanner.next() {
            let brace = matches!(&piece, Piece::Word(word) if word == "{");
            if inside > 0 {
                match &piece {
                    Piece::Word(word) if word == "{" => inside += 1,
                    Piece::Word(word) if word == "}" => inside -= 1,
                    _ => {}
                }
                continue;
            }
            let function = match &before {
                [Piece::Word(name), Piece::Open, Piece::Close] => Some(name),
                [_, Piece::Word(word), Piece::Word(name)] if word == "function" => Some(name),
                _ => None,
            };
            if let Some(name) = function.filter(|_| brace) {
                if let Some(name) = name.strip_prefix("prompt_") {
                    old.own.insert(name.to_owned());
                }
                inside = 1;
                continue;
            }
            match &piece {
                Piece::Value(name, more, value) => old.set(name, *more, value, &mut scanner.locals),
                Piece::List(name, more, words) => {
                    for name in names(name) {
                        let Some(name) = name.strip_prefix(PREFIX) else {
                            continue;
                        };
                        let list = old.lists.entry(name.to_owned()).or_default();
                        if !more {
                            list.clear();
                        }
                        list.extend(words.iter().cloned());
                    }
                }
                _ => {}
            }
            before.rotate_left(1);
            before[2] = piece;
        }
        old
    }

    fn set(&mut self, name: &str, more: bool, value: &str, locals: &mut BTreeMap<String, String>) {
        for name in names(name) {
            let all = match name.strip_prefix(PREFIX) {
                Some(_) => &mut self.values,
                None => &mut *locals,
            };
            let key = name.strip_prefix(PREFIX).unwrap_or(&name);
            let one = all.entry(key.to_owned()).or_default();
            if !more {
                one.clear();
            }
            one.push_str(value);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty() && self.lists.is_empty()
    }

    pub fn list(&self, name: &str) -> &[String] {
        self.lists.get(name).map_or(&[], Vec::as_slice)
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
    }

    /// Of a segment: its own, or the one for all of them.
    pub fn of(&self, segment: &str, name: &str) -> Option<&str> {
        let own = format!("{}_{name}", segment.to_uppercase());
        self.get(&own).or_else(|| self.get(name))
    }

    /// What a value draws: without its colors, and with its `\uE0B0` as the
    /// letters they are.
    pub fn drawn(&self, name: &str) -> Option<String> {
        self.get(name).map(drawn)
    }
}

pub fn drawn(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        match c {
            '\\' => {
                let Some(kind) = rest.chars().next() else {
                    break;
                };
                rest = &rest[kind.len_utf8()..];
                let most = match kind {
                    'u' => 4,
                    'U' => 8,
                    _ => 0,
                };
                let digits: String = rest
                    .chars()
                    .take(most)
                    .take_while(char::is_ascii_hexdigit)
                    .collect();
                match u32::from_str_radix(&digits, 16) {
                    Ok(code) => out.extend(char::from_u32(code)),
                    Err(_) => out.push(kind),
                }
                rest = &rest[digits.len()..];
            }
            '%' => {
                // `%242F`, `%F{red}`, `%f`, `%{...%}`.
                rest = rest.trim_start_matches(|c: char| c.is_ascii_digit());
                let Some(kind) = rest.chars().next() else {
                    break;
                };
                rest = &rest[kind.len_utf8()..];
                match kind {
                    '%' => out.push('%'),
                    'F' | 'K' if rest.starts_with('{') => {
                        rest = rest.split_once('}').map_or("", |r| r.1);
                    }
                    '{' => rest = rest.split_once("%}").map_or("", |r| r.1),
                    _ => {}
                }
            }
            c => out.push(c),
        }
    }
    out
}

/// `A_{X,Y}_B` is two names.
fn names(name: &str) -> Vec<String> {
    let whole = || vec![name.to_owned()];
    let Some((start, rest)) = name.split_once('{') else {
        return whole();
    };
    let Some((middle, end)) = rest.split_once('}') else {
        return whole();
    };
    let ends = names(end);
    let each = |middle: &str| {
        let join = |end: &String| format!("{start}{middle}{end}");
        ends.iter().map(join).collect::<Vec<_>>()
    };
    middle.split(',').flat_map(each).collect()
}

/// What a script is made of, as far as it matters here.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    Word(String),
    /// `NAME=value`, or `NAME+=value`.
    Value(String, bool, String),
    /// `NAME=(...)`
    List(String, bool, Vec<String>),
    Open,
    Close,
    /// Of a command.
    End,
}

struct Scanner<'a> {
    chars: Peekable<Chars<'a>>,
    /// The variables that are not of powerlevel10k.
    locals: BTreeMap<String, String>,
}

impl Scanner<'_> {
    fn next(&mut self) -> Option<Piece> {
        loop {
            match self.chars.peek()? {
                ' ' | '\t' => {
                    self.chars.next();
                }
                '#' => while self.chars.next_if(|c| *c != '\n').is_some() {},
                '\n' | ';' | '&' | '|' => {
                    self.chars.next();
                    return Some(Piece::End);
                }
                '(' => {
                    self.chars.next();
                    return Some(Piece::Open);
                }
                ')' => {
                    self.chars.next();
                    return Some(Piece::Close);
                }
                _ => return Some(self.word()),
            }
        }
    }

    fn word(&mut self) -> Piece {
        let mut text = String::new();
        // Where the value starts, and whether it is added to what there was.
        let mut name: Option<(String, bool)> = None;
        while let Some(c) = self.chars.peek().copied() {
            match c {
                ' ' | '\t' | '\n' | ';' | '&' | '|' | ')' => break,
                '(' => {
                    let Some((name, more)) = name.take_if(|_| text.is_empty()) else {
                        break;
                    };
                    self.chars.next();
                    return Piece::List(name, more, self.list());
                }
                '=' if name.is_none() => {
                    self.chars.next();
                    let bare = text.strip_suffix('+');
                    let more = bare.is_some();
                    let bare = bare.unwrap_or(&text);
                    let good = |c: char| c.is_ascii_alphanumeric() || "_{},".contains(c);
                    if !bare.is_empty() && bare.chars().all(good) {
                        name = Some((bare.to_owned(), more));
                        text.clear();
                    } else {
                        text.push('=');
                    }
                }
                _ => self.one(&mut text),
            }
        }
        match name {
            Some((name, more)) => Piece::Value(name, more, text),
            None => Piece::Word(text),
        }
    }

    /// The words up to the parenthesis that closes a list.
    fn list(&mut self) -> Vec<String> {
        let mut words = Vec::new();
        while let Some(c) = self.chars.peek().copied() {
            match c {
                ')' => {
                    self.chars.next();
                    break;
                }
                '#' => while self.chars.next_if(|c| *c != '\n').is_some() {},
                c if c.is_whitespace() || "(;&|".contains(c) => {
                    self.chars.next();
                }
                _ => {
                    let mut text = String::new();
                    while let Some(c) = self.chars.peek() {
                        if c.is_whitespace() || ")(;&|".contains(*c) {
                            break;
                        }
                        self.one(&mut text);
                    }
                    words.push(text);
                }
            }
        }
        words
    }

    /// One letter of a word, or all that is between quotes.
    fn one(&mut self, text: &mut String) {
        match self.chars.next() {
            Some('\\') => match self.chars.next() {
                // The line goes on.
                Some('\n') | None => {}
                Some(c) => text.push(c),
            },
            Some('\'') => text.extend(self.chars.by_ref().take_while(|c| *c != '\'')),
            Some('"') => {
                while let Some(c) = self.chars.next() {
                    match c {
                        '"' => break,
                        '\\' => match self.chars.next() {
                            Some(c) if "\"\\$`".contains(c) => text.push(c),
                            Some(c) => text.extend(['\\', c]),
                            None => {}
                        },
                        '$' => self.variable(text),
                        c => text.push(c),
                    }
                }
            }
            Some('$') => {
                if self.chars.next_if_eq(&'\'').is_some() {
                    while let Some(c) = self.chars.next().filter(|c| *c != '\'') {
                        text.push(c);
                        if c == '\\' {
                            text.extend(self.chars.next());
                        }
                    }
                } else {
                    self.variable(text);
                }
            }
            Some(c) => text.push(c),
            None => {}
        }
    }

    /// After a `$`: a variable that is known, or what is written. An order in
    /// parentheses is stepped over.
    fn variable(&mut self, text: &mut String) {
        let mut name = String::new();
        match self.chars.peek() {
            Some(open @ ('{' | '(')) => {
                let (open, close) = (*open, if *open == '{' { '}' } else { ')' });
                let mut depth = 0usize;
                for c in self.chars.by_ref() {
                    name.push(c);
                    if c == open {
                        depth += 1;
                    } else if c == close {
                        depth -= 1;
                    }
                    if depth == 0 {
                        break;
                    }
                }
            }
            _ => {
                while let Some(c) = self
                    .chars
                    .next_if(|c| c.is_ascii_alphanumeric() || *c == '_')
                {
                    name.push(c);
                }
            }
        }
        let bare = name.trim_start_matches('{').trim_end_matches('}');
        match self.locals.get(bare) {
            Some(value) => text.push_str(value),
            None => {
                text.push('$');
                text.push_str(&name);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = r#"
# POWERLEVEL9K_MODE=ascii
() {
  emulate -L zsh -o extended_glob
  unset -m '(POWERLEVEL9K_*|DEFAULT_USER)~POWERLEVEL9K_GITSTATUS_DIR'
  [[ $ZSH_VERSION == (5.<1->*|<6->.*) ]] || return
  typeset -g POWERLEVEL9K_MODE=nerdfont-v3
  typeset -g POWERLEVEL9K_LEFT_PROMPT_ELEMENTS=(
    dir       # where (I am)
    # time
    vcs
    newline 'prompt_char'
  )
  POWERLEVEL9K_RIGHT_PROMPT_ELEMENTS=(status)
  POWERLEVEL9K_RIGHT_PROMPT_ELEMENTS+=(time)
  local blue='#60a5fa' red=196
  typeset -g POWERLEVEL9K_{LEFT,RIGHT}_{LEFT,RIGHT}_WHITESPACE=
  typeset -g POWERLEVEL9K_DIR_FOREGROUND=$blue
  typeset -g POWERLEVEL9K_STATUS_ERROR_FOREGROUND="${red}"  # it failed
  typeset -g POWERLEVEL9K_TIME_FORMAT='%D{%H:%M:%S}'
  typeset -g POWERLEVEL9K_LEFT_SEGMENT_SEPARATOR='%246F\uE0B0'
  function my_git_formatter() {
    emulate -L zsh
    if [[ -n $1 ]]; then
      typeset -g POWERLEVEL9K_MODE=flat  # don't
    fi
    { local x="}" }
  }
  function prompt_olmeca() { p10k segment -t "$(id -un)" }
  typeset -g POWERLEVEL9K_RUNS="$(touch /tmp/never)"
  typeset -g POWERLEVEL9K_TRANSIENT_PROMPT=always
}
(( ${#p10k_config_opts} )) && setopt ${p10k_config_opts[@]}
"#;

    #[test]
    fn what_the_file_says() {
        let old = Old::read(TEXT);
        assert_eq!(old.get("MODE"), Some("nerdfont-v3"));
        assert_eq!(
            old.list("LEFT_PROMPT_ELEMENTS"),
            ["dir", "vcs", "newline", "prompt_char"]
        );
        assert_eq!(old.list("RIGHT_PROMPT_ELEMENTS"), ["status", "time"]);
        for name in ["LEFT_LEFT", "LEFT_RIGHT", "RIGHT_LEFT", "RIGHT_RIGHT"] {
            assert_eq!(old.get(&format!("{name}_WHITESPACE")), Some(""));
        }
        assert_eq!(old.get("DIR_FOREGROUND"), Some("#60a5fa"));
        assert_eq!(old.get("STATUS_ERROR_FOREGROUND"), Some("196"));
        assert_eq!(old.get("TIME_FORMAT"), Some("%D{%H:%M:%S}"));
        assert_eq!(old.get("TRANSIENT_PROMPT"), Some("always"));
        assert_eq!(old.own, BTreeSet::from(["olmeca".to_owned()]));
        // It stays as it was written: nobody has run it.
        assert_eq!(old.get("RUNS"), Some("$(touch /tmp/never)"));
        assert_eq!(old.of("dir", "FOREGROUND"), Some("#60a5fa"));
        assert_eq!(old.of("vcs", "MODE"), Some("nerdfont-v3"));
    }

    #[test]
    fn what_a_value_draws() {
        for (text, want) in [
            ("%246F\\uE0B1", "\u{e0b1}"),
            ("%242F╭─", "╭─"),
            ("%F{blue}·%f", "·"),
            ("%{%}", ""),
            ("100%%", "100%"),
            ("\\UF0001x", "\u{f0001}x"),
            ("%", ""),
            ("\\", ""),
        ] {
            assert_eq!(drawn(text), want, "{text}");
        }
    }

    #[test]
    fn half_a_file_ends_well() {
        for (at, _) in TEXT.char_indices() {
            Old::read(&TEXT[..at]);
            Old::read(&TEXT[at..]);
        }
        assert!(Old::read("echo hi\n").is_empty());
    }
}
