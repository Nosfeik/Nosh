//! What a person chooses in the configurator: a value that is nosh's own again
//! leaves the file, which only says what is different.

use crate::section::Config;
use crate::{File, Section};
use toml_edit::{DocumentMut, Item, Table};

impl File {
    /// Changes values as [`File::update`] does, and takes out the keys that go
    /// back to nosh's own value. One with a comment beside it stays and says
    /// it: the comment is about that key.
    pub fn choose(&mut self, change: impl FnOnce(&mut Config)) {
        let before = self.document.clone();
        self.update(change);
        let changed: Vec<String> = self
            .document
            .iter()
            .filter(|(key, item)| {
                item.is_value() && before.get(key).map(Item::to_string) != Some((*item).to_string())
            })
            .map(|(key, _)| key.to_owned())
            .collect();
        for key in changed {
            self.forget(&key);
        }
    }

    /// Puts back nosh's own values of some keys. The rest of the file stays.
    pub fn restore<S: Section + Default + Clone>(
        &mut self,
        section: impl Fn(&mut Config) -> &mut S,
        keys: &[&str],
    ) {
        // Through its own reader, so that each section says what its keys are.
        let mut root = Table::new();
        let now = section(&mut self.config.clone()).clone();
        now.write(&S::default(), &mut root);
        for key in keys {
            root.remove(key);
        }
        let mut problems = Vec::new();
        let kept = S::read(
            &mut crate::section::Reader::new(&root, &mut problems),
            &S::default(),
        );
        self.update(|config| *section(config) = kept);
        for key in keys {
            self.forget(key);
        }
    }

    /// Takes a key out, if the settings say the same without it.
    fn forget(&mut self, key: &str) {
        let Some(value) = self.document.get(key).and_then(Item::as_value) else {
            return;
        };
        let beside = value.decor().suffix().and_then(|s| s.as_str());
        if beside.is_some_and(|s| s.contains('#')) {
            return;
        }
        let mut without = self.document.clone();
        take_out(&mut without, key);
        let read = Config::read(without.as_table(), &self.config, &mut Vec::new());
        if read == self.config {
            self.document = without;
        }
    }
}

/// Removes a key. The comments over it go to what comes next.
fn take_out(document: &mut DocumentMut, key: &str) {
    let next = document
        .iter()
        .map(|(name, _)| name.to_owned())
        .skip_while(|name| name != key)
        .nth(1);
    let Some((name, _)) = document.remove_entry(key) else {
        return;
    };
    let over = name.leaf_decor().prefix().and_then(|p| p.as_str());
    let over = over.unwrap_or_default().to_owned();
    if !over.contains('#') {
        return;
    }
    let join = |old: Option<&str>| format!("{over}{}", old.unwrap_or_default());
    let Some(next) = next else {
        let old = document.trailing().as_str().map(str::to_owned);
        document.set_trailing(join(old.as_deref()));
        return;
    };
    if let Some(Item::Table(table)) = document.get_mut(&next) {
        let old = table.decor().prefix().and_then(|p| p.as_str());
        let new = join(old);
        table.decor_mut().set_prefix(new);
        return;
    }
    if let Some(mut key) = document.key_mut(&next) {
        let old = key.leaf_decor().prefix().and_then(|p| p.as_str());
        let new = join(old);
        key.leaf_decor_mut().set_prefix(new);
    }
}

#[cfg(test)]
mod tests {
    use crate::section::{Mark, Piece};
    use crate::{Accent, File, Mode};
    use std::path::Path;

    const TEXT: &str = "\
# My prompt.
mark = \"logo\"
theme = \"light\" # by day
# As in the old dotfiles.
accent = \"blue\"
future = 3

[styles]
ip = \"accent bold\"
";

    fn file(text: &str) -> File {
        File::of(Path::new("/nowhere/config.toml"), text).unwrap()
    }

    #[test]
    fn nosh_s_own_values_are_not_written() {
        let mut file = file(TEXT);
        file.choose(|c| c.prompt.mark = Mark::Ghost);
        file.choose(|c| c.look.accent = Accent::Nosbar);
        file.choose(|c| c.look.theme = None);
        let want = "\
# My prompt.
theme = \"system\" # by day
# As in the old dotfiles.
future = 3

[styles]
ip = \"accent bold\"
";
        assert_eq!(file.text(), want);
    }

    #[test]
    fn other_values_are_written_in_their_place() {
        let mut file = file(TEXT);
        file.choose(|c| {
            c.look.theme = Some(Mode::Dark);
            c.prompt.pieces = vec![Piece::Dir];
        });
        let text = file.text();
        assert!(text.contains("theme = \"dark\" # by day"), "{text}");
        assert!(text.contains("pieces = [\"dir\"]\n"), "{text}");
        assert!(text.contains("mark = \"logo\""), "{text}");
        assert!(text.find("pieces") < text.find("[styles]"), "{text}");
    }

    #[test]
    fn the_last_comment_stays_too() {
        let mut file = file("# Alone.\nmark = \"none\"\n");
        file.choose(|c| c.prompt.mark = Mark::Ghost);
        assert_eq!(file.text(), "# Alone.\n");
    }

    #[test]
    fn a_page_goes_back() {
        let mut file = file("mark = \"nonsense\"\nslow = 3\nspacing = false\naccent = \"blue\"\n");
        file.restore(|c| &mut c.prompt, &["mark", "spacing"]);
        assert_eq!(file.text(), "slow = 3\naccent = \"blue\"\n");
        assert_eq!(file.config().prompt.slow, 3);
        assert!(file.config().prompt.spacing);
        file.restore(|c| &mut c.look, &["accent"]);
        assert_eq!(file.text(), "slow = 3\n");
        file.choose(|c| c.look.colors = Some(crate::Depth::Ansi256));
        assert_eq!(file.text(), "slow = 3\ncolors = 256\n");
        file.choose(|c| c.look.colors = None);
        assert_eq!(file.text(), "slow = 3\n");
    }
}
