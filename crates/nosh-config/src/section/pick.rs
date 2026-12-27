//! The pickers and the index of files: `[keys]`, `fzf-keys`, `wordlists`,
//! `locate-roots` and `locate-skip`.

use super::{Reader, Section, set, set_texts};
use std::collections::BTreeMap;
use toml_edit::{Array, Table, Value};

/// What a key can open, and its own key. The first three are those of fzf's
/// key bindings, for the same things.
pub const KEYS: &[(&str, &str)] = &[
    ("files", "ctrl-t"),
    ("history", "ctrl-r"),
    ("dirs", "alt-c"),
    ("wordlists", "alt-i"),
    ("targets", "alt-o"),
    ("templates", "alt-e"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    /// `[keys]`: the ones that are not the usual. `""` for no key.
    pub keys: BTreeMap<String, String>,
    /// `fzf-keys = true`: Ctrl+T, Ctrl+R and Alt+C stay with fzf when it is
    /// loaded and they were not given to anything in `[keys]`.
    pub fzf_keys: bool,
    /// Folders with wordlists of one's own.
    pub wordlists: Vec<String>,
    /// Where the index of files starts.
    pub locate_roots: Vec<String>,
    /// What it leaves out besides the usual; `!name` brings one back.
    pub locate_skip: Vec<String>,
}

impl Default for Pick {
    fn default() -> Self {
        Self {
            keys: BTreeMap::new(),
            fzf_keys: false,
            wordlists: Vec::new(),
            locate_roots: vec!["/".to_owned()],
            locate_skip: Vec::new(),
        }
    }
}

impl Pick {
    /// The key of each thing, as zsh's `bindkey` wants it; nothing for one
    /// without a key.
    pub fn bindings(&self) -> Vec<(&'static str, String)> {
        let bound = |(name, own): &(&'static str, &str)| {
            let key = self.keys.get(*name).map_or(*own, String::as_str);
            (*name, bindkey(key).unwrap_or_default())
        };
        KEYS.iter().map(bound).collect()
    }
}

/// `ctrl-t`, `alt-w`, `alt-shift-f`, `ctrl-x ctrl-f`, `f3` or what `bindkey`
/// takes (`^T`, `^[w`), as `bindkey` takes it. `None` if it is not a key.
pub fn bindkey(text: &str) -> Option<String> {
    let strokes: Option<Vec<String>> = text.split_whitespace().map(stroke).collect();
    Some(strokes?.concat())
}

fn stroke(text: &str) -> Option<String> {
    if text.starts_with('^') || text.starts_with("\\e") {
        return Some(text.to_owned());
    }
    let (mut ctrl, mut alt, mut shift) = (false, false, false);
    let mut rest = text;
    while let Some((name, after)) = rest.split_once(['-', '+']).filter(|(_, a)| !a.is_empty()) {
        match name.to_ascii_lowercase().as_str() {
            "ctrl" | "control" | "c" => ctrl = true,
            "alt" | "meta" | "m" => alt = true,
            "shift" | "s" => shift = true,
            _ => return None,
        }
        rest = after;
    }
    let start = if alt { "^[" } else { "" };
    let lower = rest.to_ascii_lowercase();
    let mut letters = rest.chars();
    let key = match (letters.next()?, letters.next()) {
        (c, None) if ctrl && (c.is_ascii_alphabetic() || "@[\\]^_/".contains(c)) => {
            format!(
                "^{}",
                if c == '/' {
                    '_'
                } else {
                    c.to_ascii_uppercase()
                }
            )
        }
        (_, None) if ctrl => return None,
        (c, None) if shift => c.to_uppercase().collect(),
        (c, None) if c == '^' || c == '\\' => format!("\\{c}"),
        (c, None) => c.to_string(),
        _ if ctrl && lower == "space" => "^@".to_owned(),
        _ if ctrl || shift => return None,
        _ => match lower.as_str() {
            "space" => " ".to_owned(),
            "tab" => "^I".to_owned(),
            "enter" => "^M".to_owned(),
            "f1" => "^[OP".to_owned(),
            "f2" => "^[OQ".to_owned(),
            "f3" => "^[OR".to_owned(),
            "f4" => "^[OS".to_owned(),
            "f5" => "^[[15~".to_owned(),
            "f6" => "^[[17~".to_owned(),
            "f7" => "^[[18~".to_owned(),
            "f8" => "^[[19~".to_owned(),
            "f9" => "^[[20~".to_owned(),
            "f10" => "^[[21~".to_owned(),
            "f11" => "^[[23~".to_owned(),
            "f12" => "^[[24~".to_owned(),
            _ => return None,
        },
    };
    Some(format!("{start}{key}"))
}

fn texts(value: &Value) -> Option<Vec<String>> {
    if let Some(text) = value.as_str() {
        // In a variable: `~/listas:/srv/listas`, or an array.
        let parts = text.split([':', ',']).filter(|t| !t.is_empty());
        return Some(parts.map(str::to_owned).collect());
    }
    value
        .as_array()?
        .iter()
        .map(|v| v.as_str().map(str::to_owned))
        .collect()
}

impl Section for Pick {
    fn read(keys: &mut Reader<'_>, last: &Self) -> Self {
        let own = Self::default();
        let known = |key: &str| bindkey(key).is_some();
        Self {
            keys: keys.texts("keys", &last.keys, known),
            fzf_keys: keys.bool("fzf-keys", own.fzf_keys, last.fzf_keys),
            wordlists: keys.get("wordlists", own.wordlists, &last.wordlists, texts),
            locate_roots: keys.get("locate-roots", own.locate_roots, &last.locate_roots, |v| {
                texts(v).filter(|roots| roots.iter().all(|r| r.starts_with(['/', '~'])))
            }),
            locate_skip: keys.get("locate-skip", own.locate_skip, &last.locate_skip, texts),
        }
    }

    fn write(&self, before: &Self, root: &mut Table) {
        set_texts(root, "keys", &self.keys, &before.keys);
        if self.fzf_keys != before.fzf_keys {
            set(root, "fzf-keys", self.fzf_keys);
        }
        for (key, new, old) in [
            ("wordlists", &self.wordlists, &before.wordlists),
            ("locate-roots", &self.locate_roots, &before.locate_roots),
            ("locate-skip", &self.locate_skip, &before.locate_skip),
        ] {
            if new != old {
                set(root, key, new.iter().map(String::as_str).collect::<Array>());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_written_as_people_say_them() {
        for (text, want) in [
            ("ctrl-t", Some("^T")),
            ("Ctrl+T", Some("^T")),
            ("alt-c", Some("^[c")),
            ("alt-C", Some("^[C")),
            ("alt-shift-c", Some("^[C")),
            ("ctrl-x ctrl-f", Some("^X^F")),
            ("ctrl-x f", Some("^Xf")),
            ("alt--", Some("^[-")),
            ("ctrl-space", Some("^@")),
            ("f3", Some("^[OR")),
            ("^[w", Some("^[w")),
            ("", Some("")),
            ("ctrl-1", None),
            ("super-t", None),
            ("ctrl-shift-tab", None),
        ] {
            assert_eq!(bindkey(text).as_deref(), want, "{text:?}");
        }
        for (_, key) in KEYS {
            assert!(bindkey(key).is_some());
        }
    }

    #[test]
    fn the_settings_change_some_keys() {
        let mut pick = Pick::default();
        pick.keys.insert("files".into(), "alt-j".into());
        pick.keys.insert("targets".into(), String::new());
        let bound = pick.bindings();
        assert_eq!(bound[0], ("files", "^[j".to_owned()));
        assert_eq!(bound[1], ("history", "^R".to_owned()));
        assert_eq!(bound[4], ("targets", String::new()));
    }
}
