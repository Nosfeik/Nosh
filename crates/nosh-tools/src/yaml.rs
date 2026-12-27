//! As much YAML as `lsd`'s settings have: keys, a level inside of them, and
//! lists of words. What it does not understand stays as it is.

#[derive(Debug, Clone, Default)]
pub struct Yaml {
    /// Each key of the first level, and its lines.
    blocks: Vec<(String, Vec<String>)>,
}

impl Yaml {
    pub fn parse(text: &str) -> Self {
        let mut blocks: Vec<(String, Vec<String>)> = Vec::new();
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed == "---" {
                continue;
            }
            let inside = line.starts_with([' ', '\t', '-']);
            match (inside, line.split_once(':'), blocks.last_mut()) {
                (false, Some((key, _)), _) => {
                    let key = key.trim().to_owned();
                    // Twice the same is an error for `lsd`; the last one wins.
                    blocks.retain(|b| b.0 != key);
                    blocks.push((key, vec![line.to_owned()]));
                }
                (true, _, Some(block)) => block.1.push(line.to_owned()),
                _ => {}
            }
        }
        Self { blocks }
    }

    fn block(&self, key: &str) -> Option<&Vec<String>> {
        self.blocks.iter().find(|b| b.0 == key).map(|b| &b.1)
    }

    /// `size`, or `sorting.column` for one that is inside.
    pub fn get(&self, key: &str) -> Option<String> {
        let line = match key.split_once('.') {
            None => self.block(key)?.first()?,
            Some((outer, inner)) => self.block(outer)?.iter().skip(1).find(|line| {
                let name = line.trim_start().split_once(':').map(|l| l.0);
                name == Some(inner)
            })?,
        };
        scalar(line.split_once(':')?.1)
    }

    pub fn list(&self, key: &str) -> Vec<String> {
        let Some(lines) = self.block(key) else {
            return Vec::new();
        };
        // `[a, b]`, or one `- a` in each line.
        if let Some(inline) = self.get(key) {
            let words = inline.trim_matches(['[', ']']).split(',');
            return words.filter_map(scalar).collect();
        }
        let items = lines.iter().skip(1);
        items
            .filter_map(|l| scalar(l.trim_start().strip_prefix('-')?))
            .collect()
    }

    pub fn set(&mut self, key: &str, value: &str) {
        let Some((outer, inner)) = key.split_once('.') else {
            self.blocks.retain(|b| b.0 != key);
            self.blocks
                .push((key.to_owned(), vec![format!("{key}: {value}")]));
            return;
        };
        if !self.blocks.iter().any(|b| b.0 == outer) {
            self.blocks.push((outer.to_owned(), Vec::new()));
        }
        let Some((_, lines)) = self.blocks.iter_mut().find(|b| b.0 == outer) else {
            return;
        };
        let indent = lines
            .get(1)
            .map_or(2, |l| l.len() - l.trim_start().len())
            .max(1);
        lines.retain(|line| {
            let name = line.trim_start().split_once(':').map(|l| l.0);
            line.starts_with([' ', '\t']) && name != Some(inner)
        });
        lines.insert(0, format!("{outer}:"));
        lines.push(format!("{}{inner}: {value}", " ".repeat(indent)));
    }

    pub fn set_list(&mut self, key: &str, items: &[&str]) {
        self.set(key, "");
        if let Some((_, lines)) = self.blocks.iter_mut().find(|b| b.0 == key) {
            *lines = vec![format!("{key}:")];
            lines.extend(items.iter().map(|i| format!("  - {i}")));
        }
    }

    pub fn text(&self) -> String {
        let lines = self.blocks.iter().flat_map(|b| &b.1);
        lines.map(|l| format!("{l}\n")).collect()
    }
}

/// A word without its quotes and its comment.
fn scalar(text: &str) -> Option<String> {
    let text = text.trim();
    for quote in ['"', '\''] {
        if let Some(rest) = text.strip_prefix(quote) {
            return Some(rest.split(quote).next()?.to_owned());
        }
    }
    let text = match text.find(" #") {
        Some(at) => text[..at].trim_end(),
        None if text.starts_with('#') => "",
        None => text,
    };
    (!text.is_empty()).then(|| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const YOURS: &str = "\
# == Color ==
color:
  # When
  when: always
  theme: custom # mine
blocks:
  - permission
  - name
size: short
icons:
    when: always
    separator: \" \"
";

    #[test]
    fn what_is_yours_stays() {
        let mut yaml = Yaml::parse(YOURS);
        assert_eq!(yaml.get("color.when").as_deref(), Some("always"));
        assert_eq!(yaml.get("color.theme").as_deref(), Some("custom"));
        assert_eq!(yaml.get("icons.separator").as_deref(), Some(" "));
        assert_eq!(yaml.get("sorting.column"), None);
        assert_eq!(yaml.list("blocks"), ["permission", "name"]);
        yaml.set("icons.when", "never");
        yaml.set("sorting.dir-grouping", "first");
        yaml.set_list("blocks", &["size", "name"]);
        yaml.set("size", "bytes");
        let again = Yaml::parse(&yaml.text());
        assert_eq!(again.get("icons.when").as_deref(), Some("never"));
        assert_eq!(again.get("icons.separator").as_deref(), Some(" "));
        assert_eq!(again.get("sorting.dir-grouping").as_deref(), Some("first"));
        assert_eq!(again.list("blocks"), ["size", "name"]);
        assert_eq!(again.get("size").as_deref(), Some("bytes"));
        assert!(again.text().contains("    when: never\n"));
    }

    #[test]
    fn nonsense_is_nothing() {
        for text in ["", "- a\n", "{a: 1}", "\u{feff}", ":::", "a\nb"] {
            let _ = Yaml::parse(text).text();
        }
        assert!(Yaml::parse("blocks: [size, name]").list("blocks") == ["size", "name"]);
    }
}
