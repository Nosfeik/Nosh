//! What can come in the place of a word, in the order it is shown.

/// Groups of candidates for one word.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Answer {
    /// Characters of the word that stay as they are: `--script=` in
    /// `--script=vul`.
    pub skip: usize,
    pub groups: Vec<Group>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub what: What,
    /// zsh's name for this sort of thing (`hosts`, `options`), for the styles
    /// of the user.
    pub tag: &'static str,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    /// Sets that are lined up together, each with its own options.
    Matches(Vec<Set>),
    /// Files that match a pattern of zsh; all of them when it is empty.
    Files(&'static str),
    Dirs,
    /// The name of a command.
    Commands,
    /// Another command line, which starts at this word.
    Line(usize),
    /// Nothing can be offered: only what is expected here.
    Message,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Set {
    pub items: Vec<Item>,
    /// They answer to what was typed, but do not begin like it.
    pub loose: bool,
    /// Written as they are, without protecting `$`.
    pub raw: bool,
    pub suffix: Suffix,
}

/// What goes after the word once it is chosen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Suffix {
    #[default]
    Space,
    Nothing,
    /// It goes away if a space is typed.
    Sign(char),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Item {
    /// What is written in the line.
    pub value: String,
    /// What is seen in the list, when it is something shorter.
    pub shown: String,
    pub note: String,
}

impl Item {
    pub fn new(value: impl Into<String>, note: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            shown: String::new(),
            note: note.into(),
        }
    }
}

impl Set {
    pub fn of(items: Vec<Item>) -> Self {
        Self {
            items,
            ..Self::default()
        }
    }
}

impl Answer {
    /// Fields for zsh: how much stays, and then `group`, kind, tag, title and
    /// detail; `set`, options, what is shown (`name:note`) and what is written
    /// (nothing when it is the same).
    pub fn fields(&self) -> Vec<Vec<u8>> {
        let mut out = vec![self.skip.to_string()];
        for group in &self.groups {
            let (kind, detail) = match &group.what {
                What::Matches(_) => ("matches", String::new()),
                What::Files(pattern) => ("files", (*pattern).to_owned()),
                What::Dirs => ("dirs", String::new()),
                What::Commands => ("commands", String::new()),
                What::Line(at) => ("line", at.to_string()),
                What::Message => ("message", String::new()),
            };
            out.extend([
                "group".to_owned(),
                kind.to_owned(),
                group.tag.to_owned(),
                group.title.clone(),
                detail,
            ]);
            if let What::Matches(sets) = &group.what {
                for set in sets.iter().filter(|s| !s.items.is_empty()) {
                    out.extend(set.fields());
                }
            }
        }
        out.into_iter().map(String::into_bytes).collect()
    }
}

impl Set {
    fn fields(&self) -> [String; 4] {
        let mut options = Vec::new();
        if self.loose {
            options.push("-U".to_owned());
        }
        if self.raw {
            options.push("-Q".to_owned());
        }
        match self.suffix {
            Suffix::Space => {}
            Suffix::Nothing => options.extend(["-S".to_owned(), String::new()]),
            Suffix::Sign(sign) => options.extend(["-qS".to_owned(), sign.to_string()]),
        }
        let shown: Vec<String> = self.items.iter().map(Item::line).collect();
        let values = if self.items.iter().all(|i| i.shown.is_empty()) {
            Vec::new()
        } else {
            self.items.iter().map(|i| i.value.as_str()).collect()
        };
        [
            "set".to_owned(),
            options.join("\0"),
            shown.join("\0"),
            values.join("\0"),
        ]
    }
}

impl Item {
    /// `name:note`, as `_describe` reads it.
    fn line(&self) -> String {
        let name = if self.shown.is_empty() {
            &self.value
        } else {
            &self.shown
        };
        let mut line = String::with_capacity(name.len() + self.note.len() + 1);
        for c in name.chars() {
            if matches!(c, ':' | '\\') {
                line.push('\\');
            }
            line.push(c);
        }
        if !self.note.is_empty() {
            line.push(':');
            line.push_str(&self.note);
        }
        line
    }
}
