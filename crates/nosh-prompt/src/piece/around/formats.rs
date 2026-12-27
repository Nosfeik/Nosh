//! Just enough of JSON, YAML, TOML and INI to find a value in the files of
//! other programs. Not to check them: what is broken is skipped, nothing here
//! fails, and whatever is written in a file, reading it ends.

/// Something inside of something, at most.
const DEEP: usize = 48;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tree {
    /// A text, a number, `true`: as it is written, without quotes.
    One(String),
    Many(Vec<Tree>),
    Named(Vec<(String, Tree)>),
}

impl Tree {
    pub fn get(&self, name: &str) -> Option<&Self> {
        let Self::Named(all) = self else { return None };
        all.iter()
            .find(|(key, _)| key == name)
            .map(|(_, tree)| tree)
    }

    pub fn at(&self, path: &[&str]) -> Option<&Self> {
        path.iter().try_fold(self, |tree, name| tree.get(name))
    }

    /// The text at the end of a path, if there is something in it.
    pub fn text(&self, path: &[&str]) -> Option<&str> {
        match self.at(path)? {
            Self::One(text) if !text.is_empty() && text != "null" => Some(text),
            _ => None,
        }
    }

    pub fn each(&self) -> &[Self] {
        match self {
            Self::Many(all) => all,
            _ => &[],
        }
    }

    fn nothing() -> Self {
        Self::One(String::new())
    }
}

// ---------------------------------------------------------------- JSON

/// JSON, with the comments and the loose commas some allow themselves.
pub fn json(text: &str) -> Tree {
    let mut reader = Reader {
        rest: text.trim_start_matches('\u{feff}'),
    };
    reader.value(0)
}

struct Reader<'a> {
    rest: &'a str,
}

impl Reader<'_> {
    /// Past the blanks and the comments, the next letter.
    fn next(&mut self) -> Option<char> {
        loop {
            self.rest = self.rest.trim_start();
            if self.rest.starts_with("//") {
                self.rest = self.rest.split_once('\n').map_or("", |(_, rest)| rest);
            } else if self.rest.starts_with("/*") {
                self.rest = self.rest.split_once("*/").map_or("", |(_, rest)| rest);
            } else {
                return self.rest.chars().next();
            }
        }
    }

    /// Takes a letter, whichever it is.
    fn skip(&mut self) {
        let mut letters = self.rest.chars();
        letters.next();
        self.rest = letters.as_str();
    }

    fn value(&mut self, deep: usize) -> Tree {
        match self.next() {
            Some('{') if deep < DEEP => {
                self.skip();
                let mut all = Vec::new();
                while let Some(letter) = self.next() {
                    match letter {
                        '}' => {
                            self.skip();
                            break;
                        }
                        ',' | ':' | ']' => self.skip(),
                        _ => {
                            let name = self.word();
                            if self.next() == Some(':') {
                                self.skip();
                                all.push((name, self.value(deep + 1)));
                            } else if name.is_empty() {
                                self.skip();
                            }
                        }
                    }
                }
                Tree::Named(all)
            }
            Some('[') if deep < DEEP => {
                self.skip();
                let mut all = Vec::new();
                while let Some(letter) = self.next() {
                    match letter {
                        ']' => {
                            self.skip();
                            break;
                        }
                        ',' | ':' | '}' => self.skip(),
                        _ => {
                            let before = self.rest.len();
                            all.push(self.value(deep + 1));
                            if self.rest.len() == before {
                                self.skip();
                            }
                        }
                    }
                }
                Tree::Many(all)
            }
            // Too deep to be anything but a trap: the rest is not read.
            Some('{' | '[') => {
                self.rest = "";
                Tree::nothing()
            }
            Some(_) => Tree::One(self.word()),
            None => Tree::nothing(),
        }
    }

    /// With quotes, or up to what ends a value.
    fn word(&mut self) -> String {
        if self.rest.starts_with(['"', '\'']) {
            let (text, rest) = quoted(self.rest);
            self.rest = rest;
            return text;
        }
        let end = self.rest.find([',', ':', '{', '}', '[', ']', '\n']);
        let (word, rest) = self.rest.split_at(end.unwrap_or(self.rest.len()));
        self.rest = rest;
        word.trim().to_owned()
    }
}

/// The text between the quotes something starts with, and what follows them.
fn quoted(text: &str) -> (String, &str) {
    let mut letters = text.chars();
    let quote = letters.next();
    let mut out = String::new();
    while let Some(letter) = letters.next() {
        if Some(letter) == quote {
            // In YAML, `''` is one of them.
            if letter == '\'' && letters.as_str().starts_with('\'') {
                letters.next();
                out.push('\'');
                continue;
            }
            break;
        }
        if letter != '\\' || quote == Some('\'') {
            out.push(letter);
            continue;
        }
        match letters.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('u') => {
                let code: String = letters.as_str().chars().take(4).collect();
                let code = u32::from_str_radix(&code, 16).ok();
                if let Some(letter) = code.and_then(char::from_u32) {
                    letters.nth(3);
                    out.push(letter);
                }
            }
            Some(other) => out.push(other),
            None => break,
        }
    }
    (out, letters.as_str())
}

// ---------------------------------------------------------------- YAML

/// The first document of a YAML of settings: lists and names by their
/// indentation, quotes, and what is written as JSON in one line. No anchors.
pub fn yaml(text: &str) -> Tree {
    let text = text.trim_start_matches('\u{feff}');
    if text.trim_start().starts_with('{') {
        return json(text);
    }
    let mut lines: Vec<(usize, &str)> = Vec::new();
    for line in text.lines() {
        let line = line.trim_end();
        if line == "---" && lines.is_empty() {
            continue;
        }
        if line == "---" || line == "..." {
            break;
        }
        let words = line.trim_start_matches([' ', '\t']);
        if !words.is_empty() && !words.starts_with('#') {
            lines.push((line.len() - words.len(), words));
        }
    }
    let Some(first) = lines.first().map(|l| l.0) else {
        return Tree::nothing();
    };
    Block { lines, at: 0 }.tree(first, 0)
}

struct Block<'a> {
    /// Its indentation, and the line without it.
    lines: Vec<(usize, &'a str)>,
    at: usize,
}

impl<'a> Block<'a> {
    fn now(&self) -> Option<(usize, &'a str)> {
        self.lines.get(self.at).copied()
    }

    /// What is under the line before, if it is further in.
    fn under(&mut self, indent: usize, deep: usize) -> Tree {
        match self.now() {
            Some((more, _)) if more > indent => self.tree(more, deep + 1),
            _ => Tree::nothing(),
        }
    }

    /// What there is with this indentation. It always takes some line.
    fn tree(&mut self, indent: usize, deep: usize) -> Tree {
        let Some((_, first)) = self.now() else {
            return Tree::nothing();
        };
        if deep > DEEP {
            self.at += 1;
            return Tree::nothing();
        }
        if item(first).is_some() {
            return Tree::Many(self.list(indent, deep));
        }
        if named(first).is_none() {
            self.at += 1;
            return scalar(first);
        }
        let mut all = Vec::new();
        while let Some((here, line)) = self.now() {
            if here < indent {
                break;
            }
            let entry = named(line).filter(|_| here == indent);
            let Some((name, value)) = entry else {
                // The rest of a text in many lines, or something else.
                if here == indent && item(line).is_some() {
                    break;
                }
                self.at += 1;
                continue;
            };
            self.at += 1;
            let value = if value.is_empty() {
                match self.now() {
                    // A list can be as far in as its name.
                    Some((same, line)) if same == indent && item(line).is_some() => {
                        Tree::Many(self.list(indent, deep + 1))
                    }
                    _ => self.under(indent, deep),
                }
            } else if value.starts_with(['|', '>']) {
                let mut text = Vec::new();
                while let Some((_, line)) = self.now().filter(|l| l.0 > indent) {
                    text.push(line);
                    self.at += 1;
                }
                Tree::One(text.join("\n"))
            } else {
                scalar(value)
            };
            all.push((name, value));
        }
        Tree::Named(all)
    }

    fn list(&mut self, indent: usize, deep: usize) -> Vec<Tree> {
        let mut all = Vec::new();
        while let Some((here, line)) = self.now() {
            if here > indent {
                self.at += 1;
                continue;
            }
            let Some(rest) = item(line).filter(|_| here == indent) else {
                break;
            };
            if rest.is_empty() {
                self.at += 1;
                all.push(self.under(indent, deep));
            } else if named(rest).is_some() || item(rest).is_some() {
                // What follows the dash is as if it was in a line of its own.
                let further = indent + line.len() - rest.len();
                self.lines[self.at] = (further, rest);
                all.push(self.tree(further, deep + 1));
            } else {
                self.at += 1;
                all.push(scalar(rest));
            }
        }
        all
    }
}

/// What follows the dash of something in a list.
fn item(line: &str) -> Option<&str> {
    let rest = line.strip_prefix('-')?;
    (rest.is_empty() || rest.starts_with([' ', '\t'])).then(|| rest.trim_start())
}

/// `name: value`.
fn named(line: &str) -> Option<(String, &str)> {
    if line.starts_with(['"', '\'']) {
        let (name, rest) = quoted(line);
        let rest = rest.trim_start().strip_prefix(':')?;
        return Some((name, bare(rest)));
    }
    if line.starts_with(['{', '[']) {
        return None;
    }
    let mut from = 0;
    while let Some(colon) = line[from..].find(':') {
        let (name, rest) = (&line[..from + colon], &line[from + colon + 1..]);
        if rest.is_empty() || rest.starts_with([' ', '\t']) {
            return Some((name.trim().to_owned(), bare(rest)));
        }
        from += colon + 1;
    }
    None
}

/// Without the blanks, or nothing if it is only a comment.
fn bare(value: &str) -> &str {
    let value = value.trim();
    if value.starts_with('#') { "" } else { value }
}

fn scalar(text: &str) -> Tree {
    if text.starts_with(['{', '[']) {
        return json(text);
    }
    if text.starts_with(['"', '\'']) {
        return Tree::One(quoted(text).0);
    }
    let text = text.split(" #").next().unwrap_or_default();
    Tree::One(text.trim().to_owned())
}

// ---------------------------------------------------------------- TOML, INI

/// Every `name = value` of a file with `[sections]`, with its section: the
/// value as it is written, without the comment after it. The values in many
/// lines are not there but for their first.
pub fn entries(text: &str) -> impl Iterator<Item = (&str, &str, &str)> {
    let mut section = "";
    let mut inside: Option<&str> = None;
    text.lines().filter_map(move |line| {
        let line = line.trim();
        // A text between `"""`.
        if let Some(quotes) = inside {
            if line.contains(quotes) {
                inside = None;
            }
            return None;
        }
        if let Some(rest) = line.strip_prefix('[') {
            section = rest.split(']').next().unwrap_or_default().trim();
            return None;
        }
        if line.starts_with(['#', ';']) {
            return None;
        }
        let (name, value) = line.split_once('=')?;
        let value = without_comment(value.trim());
        for quotes in ["\"\"\"", "'''"] {
            if value.matches(quotes).count() == 1 {
                inside = Some(quotes);
            }
        }
        Some((section, name.trim().trim_matches(['"', '\'']), value))
    })
}

/// The value of a name in a section, as a text; `""` for what is before them
/// all. In TOML, `[a]` and `b.c = 1` is `c` in `a.b`.
pub fn value(text: &str, section: &str, name: &str) -> Option<String> {
    entries(text)
        .find(|(where_, key, _)| {
            if key.contains('.') && *key != name {
                let whole = [*where_, key].map(str::trim).join(".");
                let want = [section, name].join(".");
                return whole.trim_start_matches('.') == want.trim_start_matches('.');
            }
            *key == name && where_.replace(['"', '\''], "") == section
        })
        .and_then(|(_, _, value)| plain(value))
}

/// The text of a value: `"3.12"`, the first of `["22", "20"]`, or the
/// `version` of `{ version = "22" }`.
pub fn plain(value: &str) -> Option<String> {
    let value = match value.split_once("version") {
        Some((before, after)) if before.starts_with('{') => {
            after.trim_start().strip_prefix('=').unwrap_or(after)
        }
        _ => value,
    };
    let value = value.trim_start_matches(['[', ' ', '\t']);
    let text = if value.starts_with(['"', '\'']) {
        quoted(value).0
    } else {
        let end = value.find([',', ']', '}']).unwrap_or(value.len());
        value[..end].trim().to_owned()
    };
    (!text.is_empty() && !text.starts_with('{')).then_some(text)
}

/// A `#` inside of quotes is not one.
fn without_comment(value: &str) -> &str {
    let mut open: Option<char> = None;
    for (at, letter) in value.char_indices() {
        match (open, letter) {
            (Some(quote), _) if quote == letter => open = None,
            (None, '"' | '\'') => open = Some(letter),
            (None, '#') => return value[..at].trim_end(),
            _ => {}
        }
    }
    value
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Numbers that look like chance and are always the same.
    pub struct Dice(pub u64);

    impl Dice {
        pub fn roll(&mut self, sides: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            usize::try_from(self.0 % sides.max(1) as u64).unwrap_or(0)
        }
    }

    /// A good text with some of it cut, repeated, moved and changed.
    pub fn broken(good: &str, dice: &mut Dice) -> String {
        const ODD: &[&str] = &[
            "{", "}", "[", "]", "\"", "'", ":", ": ", "- ", "-", "\n", "  ", "\t", "|", ">", "#",
            " #", "=", "\\", "\\u", "\\ud800", "\"\"\"", "é", "\u{feff}", "\0", "---", ",", "🜁",
        ];
        let mut letters: Vec<char> = good.chars().collect();
        for _ in 0..=dice.roll(12) {
            let at = dice.roll(letters.len() + 1);
            let to = (at + dice.roll(20)).min(letters.len());
            match dice.roll(4) {
                0 => drop(letters.drain(at..to)),
                1 => {
                    let copy: Vec<char> = letters[at..to].to_vec();
                    let there = dice.roll(letters.len() + 1);
                    letters.splice(there..there, copy);
                }
                2 => letters.truncate(at.max(1)),
                _ => {
                    let odd = ODD[dice.roll(ODD.len())].repeat(1 + dice.roll(3));
                    letters.splice(at..at, odd.chars());
                }
            }
        }
        letters.into_iter().collect()
    }

    const KUBE: &str = "\
apiVersion: v1
clusters:
- cluster:
    certificate-authority-data: TFMwdA==
    server: https://10.10.11.42:6443   # the lab
  name: lab
contexts:
- context:
    cluster: lab
    namespace: 'web apps'
    user: admin
  name: \"lab-admin\"
-   name: other
    context: {cluster: lab, user: dev, namespace: dev}
current-context: lab-admin
kind: Config
preferences: {}
users:
  - name: admin
    user:
      exec:
        args:
          - --region
          - eu
        command: aws
      note: |
        current-context: not-this-one
        - nor: this
";

    #[test]
    fn yaml_of_settings() {
        let tree = yaml(KUBE);
        assert_eq!(tree.text(&["current-context"]), Some("lab-admin"));
        let contexts = tree.get("contexts").unwrap().each();
        assert_eq!(contexts.len(), 2);
        assert_eq!(contexts[0].text(&["name"]), Some("lab-admin"));
        assert_eq!(
            contexts[0].text(&["context", "namespace"]),
            Some("web apps")
        );
        assert_eq!(contexts[1].text(&["context", "namespace"]), Some("dev"));
        let cluster = &tree.get("clusters").unwrap().each()[0];
        assert_eq!(
            cluster.text(&["cluster", "server"]),
            Some("https://10.10.11.42:6443")
        );
        let user = &tree.get("users").unwrap().each()[0];
        assert_eq!(user.at(&["user", "exec", "args"]).unwrap().each().len(), 2);
        assert_eq!(user.text(&["user", "exec", "command"]), Some("aws"));
        // The same, written by a program.
        let tree = yaml("{\"current-context\": \"a\", \"contexts\": [{\"name\": \"a\"}]}");
        assert_eq!(tree.text(&["current-context"]), Some("a"));
        assert_eq!(yaml("a:\n\nb: 1\n").text(&["b"]), Some("1"));
        assert_eq!(yaml("just words"), Tree::One("just words".to_owned()));
    }

    const JSON: &str = r#"{
  // as `global.json` allows
  "name": "@olmeca\/web", "version": "1.4.0", "private": true,
  "engines": { "node": ">=20", }, "list": [1, {"a": "\u00e9\n"}, []],
  /* the last one */ "none": null
}"#;

    #[test]
    fn json_of_settings() {
        let tree = json(JSON);
        assert_eq!(tree.text(&["name"]), Some("@olmeca/web"));
        assert_eq!(tree.text(&["engines", "node"]), Some(">=20"));
        assert_eq!(tree.text(&["private"]), Some("true"));
        assert_eq!(tree.text(&["none"]), None);
        let list = tree.get("list").unwrap().each();
        assert_eq!(list.len(), 3);
        assert_eq!(list[1].text(&["a"]), Some("é\n"));
        assert_eq!(json("\u{feff}[1]").each().len(), 1);
    }

    const TOML: &str = r##"
top = 1 # one
[package]
name = "nosh" # "quoted"
version = "0.1.0"
about = """
version = "9"
"""
[tool.poetry]
version = '2.0#1'
[tools]
node = ["22.1", "20"]
go = { version = "1.23", os = ["linux"] }
"npm:x" = "3"
python.version = "3.12"
[profile "my prod"]
region = eu-west-1
"##;

    #[test]
    fn files_with_sections() {
        for (section, name, text) in [
            ("", "top", "1"),
            ("package", "name", "nosh"),
            ("package", "version", "0.1.0"),
            ("tool.poetry", "version", "2.0#1"),
            ("tools", "node", "22.1"),
            ("tools", "go", "1.23"),
            ("tools", "npm:x", "3"),
            ("tools.python", "version", "3.12"),
            ("profile my prod", "region", "eu-west-1"),
        ] {
            let found = value(TOML, section, name);
            assert_eq!(found.as_deref(), Some(text), "[{section}] {name}");
        }
        assert_eq!(value(TOML, "package", "region"), None);
    }

    #[test]
    fn garbage_ends_and_breaks_nothing() {
        let mut dice = Dice(0x6e6f_7368);
        for good in [KUBE, JSON, TOML] {
            for _ in 0..4000 {
                let text = broken(good, &mut dice);
                let (one, other) = (yaml(&text), json(&text));
                let _ = (one.text(&["current-context"]), other.text(&["name"]));
                let _ = value(&text, "tools", "node");
            }
        }
        // As deep as one wants.
        for open in ["[", "{\"a\":", "- ", "{", "- a: "] {
            let _ = (json(&open.repeat(50_000)), yaml(&open.repeat(50_000)));
        }
        let stairs: String = (0..400).map(|n| format!("{}a:\n", " ".repeat(n))).collect();
        let _ = yaml(&stairs);
    }
}
