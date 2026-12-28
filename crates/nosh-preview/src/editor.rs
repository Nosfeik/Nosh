//! The settings while they are being changed.

use crate::menu;
use nosh_config::describe::{self, Part};
use nosh_config::{Accent, Config, File, Store};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Why a change could not be written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trouble {
    pub line: Option<usize>,
    pub reason: String,
}

struct Step {
    /// The file before and after the change.
    text: [String; 2],
    /// The settings before and after it.
    config: [Config; 2],
}

/// Every change goes to the file at once. The file is read again before each
/// one, so that what somebody else wrote in the meantime is not lost.
pub struct Editor {
    path: PathBuf,
    file: File,
    steps: Vec<Step>,
    trouble: Option<Trouble>,
    /// What there is while there is no file.
    start: Option<Config>,
}

const UNDO: usize = 200;

impl Editor {
    pub fn new(file: File) -> Self {
        Self {
            path: file.path().to_owned(),
            file,
            steps: Vec::new(),
            trouble: None,
            start: None,
        }
    }

    /// Starts from these settings if there is no file yet. Nothing is written
    /// until the first change, which goes with them.
    pub fn start_from(&mut self, change: impl FnOnce(&mut Config)) {
        if !self.path.exists() {
            self.file.choose(change);
            self.start = Some(self.config().clone());
        }
    }

    /// The file as it is, or as it would be if somebody had written what one
    /// starts from.
    fn read(&self) -> Result<File, nosh_config::Problem> {
        let mut file = File::open(&self.path)?;
        if let Some(start) = &self.start
            && !self.path.exists()
        {
            file.choose(|config| config.clone_from(start));
        }
        Ok(file)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn config(&self) -> &Config {
        self.file.config()
    }

    pub fn trouble(&self) -> Option<&Trouble> {
        self.trouble.as_ref()
    }

    /// The settings as they are drawn: with nosbar's own accent, when it is
    /// the one wanted and it can be known.
    pub fn resolved(&self, store: &Store) -> Config {
        let mut config = self.config().clone();
        if config.look.accent == Accent::Nosbar {
            config.look.accent = self.nosbar(store);
        }
        config
    }

    /// The accent nosbar has now, or [`Accent::Nosbar`] when nobody knows.
    pub fn nosbar(&self, store: &Store) -> Accent {
        // The variable wins over the file: this asks for nosbar's whatever
        // the file on disk says.
        let ask: BTreeMap<String, String> = [("accent".to_owned(), "nosbar".to_owned())].into();
        store.config_for(&ask).look.accent
    }

    /// Changes something and writes it. `false` when it could not be, or there
    /// was nothing to change.
    pub fn choose(&mut self, change: impl FnOnce(&mut Config)) -> bool {
        self.edit(|file| file.choose(change))
    }

    /// Whether there is something to undo.
    pub fn can_undo(&self) -> bool {
        !self.steps.is_empty()
    }

    /// Whether a part has something that is not nosh's own.
    pub fn changed(&self, part: Part) -> bool {
        menu::changed(self.config(), part)
    }

    /// Back to nosh's own values in a part.
    pub fn reset(&mut self, part: Part) -> bool {
        self.choose(|config| *config = menu::reset(config, part))
    }

    /// Back to nosh's own values in everything the window can change, and in
    /// `slow`. What is written by hand (`[styles]`, `[piece]`) stays.
    pub fn reset_all(&mut self) -> bool {
        self.choose(|config| {
            let own = std::mem::take(&mut config.prompt.own);
            for part in menu::parts() {
                *config = menu::reset(config, part);
            }
            config.prompt.own = own;
            config.prompt.slow = Config::default().prompt.slow;
        })
    }

    /// Undoes the last change. `false` when there is none left.
    pub fn undo(&mut self) -> bool {
        let Some(step) = self.steps.pop() else {
            return false;
        };
        match self.read() {
            // Somebody else wrote since: only what was chosen here goes back.
            Ok(mut file) if file.text() != step.text[1] => {
                let [before, after] = &step.config;
                file.choose(|now| back(now, before, after));
                self.write(file)
            }
            Ok(_) => match File::of(&self.path, &step.text[0]) {
                Ok(file) => self.write(file),
                Err(_) => false,
            },
            Err(problem) => {
                self.trouble = Some(trouble(&problem));
                false
            }
        }
    }

    /// Reads the file again. `true` when something in it is different.
    pub fn reload(&mut self) -> bool {
        let before = self.trouble.clone();
        match self.read() {
            Ok(file) => {
                let changed = file.config() != self.config();
                self.file = file;
                self.trouble = None;
                changed || before.is_some()
            }
            Err(problem) => {
                self.trouble = Some(trouble(&problem));
                before != self.trouble
            }
        }
    }

    fn edit(&mut self, change: impl FnOnce(&mut File)) -> bool {
        let mut file = match self.read() {
            Ok(file) => file,
            Err(problem) => {
                self.trouble = Some(trouble(&problem));
                return false;
            }
        };
        let (before, config) = (file.text(), file.config().clone());
        change(&mut file);
        let config = [config, file.config().clone()];
        let after = file.text();
        if before == after || !self.write(file) {
            return false;
        }
        self.steps.push(Step {
            text: [before, after],
            config,
        });
        if self.steps.len() > UNDO {
            self.steps.remove(0);
        }
        true
    }

    fn write(&mut self, file: File) -> bool {
        match file.save() {
            Ok(()) => {
                self.file = file;
                self.trouble = None;
                true
            }
            Err(error) => {
                self.trouble = Some(Trouble {
                    line: None,
                    reason: error.to_string(),
                });
                false
            }
        }
    }
}

/// Puts `before` where `now` still has what a change left.
fn back(now: &mut Config, before: &Config, after: &Config) {
    macro_rules! each {
        ($($section:ident.$key:ident)*) => {$(
            if now.$section.$key == after.$section.$key {
                now.$section.$key.clone_from(&before.$section.$key);
            }
        )*};
    }
    each!(prompt.layout prompt.reshape prompt.pieces prompt.lists prompt.own prompt.mark prompt.past
        prompt.keep prompt.spacing prompt.slow prompt.charset look.palette look.theme look.accent look.mine
        look.error look.colors line.commands);
    // The ones of the tools are only known by their description.
    for setting in describe::settings().filter(|s| s.part == Part::Tools) {
        let of = |config: &Config| describe::get(config, setting.key);
        if of(now) == of(after)
            && let Some(value) = of(before)
            && let Ok(new) = describe::set(now, setting.key, &value)
        {
            *now = new;
        }
    }
}

fn trouble(problem: &nosh_config::Problem) -> Trouble {
    Trouble {
        line: problem.line,
        reason: problem.reason.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nosh_config::Mode;
    use nosh_config::section::{Layout, Mark, Past, Piece};

    fn editor(name: &str, text: &str) -> Editor {
        let dir = std::env::temp_dir().join(format!("nosh-editor-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, text).unwrap();
        Editor::new(File::open(&path).unwrap())
    }

    fn on_disk(editor: &Editor) -> String {
        std::fs::read_to_string(editor.path()).unwrap()
    }

    fn end(editor: &Editor) {
        std::fs::remove_dir_all(editor.path().parent().unwrap()).unwrap();
    }

    #[test]
    fn a_piece_goes_and_comes_back() {
        let mut editor = editor("piece", "");
        let out = |c: &mut Config| *c = menu::put(c, Piece::Git, None);
        assert!(editor.choose(out));
        let text = "\
pieces = [\"result\", \"machine\", \"dir\", \"vpn\", \"target\"]
left = [\"machine\", \"dir\"]
right = [\"result\", \"vpn\", \"target\"]
";
        assert_eq!(on_disk(&editor), text);
        assert!(!editor.choose(out), "there is nothing to change");
        assert!(editor.can_undo() && editor.undo());
        assert_eq!(on_disk(&editor), "");
        assert!(!editor.can_undo() && !editor.undo());
        end(&editor);
    }

    /// Who has no settings starts from the least, and it is written with the
    /// first thing that is chosen.
    #[test]
    fn without_a_file_there_is_a_place_to_start_from() {
        let mut editor = editor("start", "");
        std::fs::remove_file(editor.path()).unwrap();
        editor.start_from(describe::minimal);
        assert_eq!(editor.config().prompt.wanted(), [Piece::Dir]);
        assert!(!editor.path().exists() && !editor.reload());
        assert!(editor.choose(|c| *c = menu::put(c, Piece::Vpn, Some((1, 0)))));
        assert!(on_disk(&editor).contains("pieces = [\"dir\", \"vpn\"]"));
        assert!(editor.undo());
        assert_eq!(editor.config().prompt.wanted(), [Piece::Dir]);
        end(&editor);
        // Whoever has a file has what it says, though it says nothing.
        let mut editor = self::editor("empty", "");
        editor.start_from(describe::minimal);
        assert_eq!(editor.config(), &Config::default());
        end(&editor);
    }

    #[test]
    fn each_part_goes_back_by_itself() {
        let text = "# Mine.\nslow = 3\nmark = \"logo\"\naccent = \"blue\"\nelse = 1\n";
        let mut editor = editor("reset", text);
        assert!(editor.changed(Part::Shape) && editor.changed(Part::Palette));
        assert!(editor.reset(Part::Shape));
        assert_eq!(
            on_disk(&editor),
            "# Mine.\nslow = 3\naccent = \"blue\"\nelse = 1\n"
        );
        assert!(!editor.changed(Part::Shape) && !editor.reset(Part::Shape));
        assert!(editor.reset(Part::Palette));
        assert_eq!(on_disk(&editor), "# Mine.\nslow = 3\nelse = 1\n");
        assert!(editor.undo() && editor.undo());
        assert_eq!(on_disk(&editor), text);
        assert!(editor.reset_all());
        assert_eq!(on_disk(&editor), "# Mine.\nelse = 1\n");
        end(&editor);
    }

    #[test]
    fn what_others_write_stays() {
        let mut editor = editor("others", "");
        assert!(editor.choose(|c| c.prompt.layout = Layout::Above));
        std::fs::write(
            editor.path(),
            "layout = \"above\"\nmark = \"logo\"\n[styles]\nip = \"error\"\n",
        )
        .unwrap();
        assert!(editor.choose(|c| c.prompt.past = Past::Dot));
        let text = on_disk(&editor);
        for line in [
            "layout = \"above\"",
            "mark = \"logo\"",
            "past = \"dot\"",
            "ip = \"error\"",
        ] {
            assert!(text.contains(line), "{line} is gone:\n{text}");
        }
        std::fs::write(editor.path(), format!("# More.\n{text}")).unwrap();
        assert!(!editor.reload(), "a comment changes nothing");
        let text = on_disk(&editor).replace("mark = \"logo\"", "mark = \"none\"");
        std::fs::write(editor.path(), text).unwrap();
        assert!(editor.undo());
        let text = on_disk(&editor);
        assert!(text.contains("# More.") && !text.contains("past"), "{text}");
        assert_eq!(editor.config().prompt.mark, Mark::None);
        end(&editor);
    }

    #[test]
    fn a_broken_file_is_not_touched() {
        let mut editor = editor("broken", "mark = \"logo\"\n");
        let broken = "mark = \"logo\"\n[styles\n";
        std::fs::write(editor.path(), broken).unwrap();
        assert!(!editor.choose(|c| c.prompt.spacing = false));
        assert_eq!(editor.trouble().unwrap().line, Some(2));
        assert_eq!(on_disk(&editor), broken);
        assert!(editor.config().prompt.spacing, "it did not happen");
        std::fs::write(editor.path(), "mark = \"none\"\n").unwrap();
        assert!(editor.reload());
        assert!(editor.trouble().is_none());
        assert_eq!(editor.config().prompt.mark, Mark::None);
        end(&editor);
    }

    #[test]
    fn values_written_by_hand_that_make_no_sense() {
        let text =
            "layout = \"sideways\"\naccent = \"#12\"\npast = \"dot\"\npieces = [\"dir\", \"x\"]\n";
        let mut editor = editor("hand", text);
        assert_eq!(editor.config().prompt.layout, Layout::Classic);
        assert_eq!(editor.config().prompt.past, Past::Dot);
        assert_eq!(editor.config().prompt.pieces.len(), 6);
        assert!(editor.choose(|c| c.prompt.layout = Layout::Side));
        assert!(on_disk(&editor).contains("layout = \"side\""));
        assert!(editor.choose(|c| c.look.theme = Some(Mode::Light)));
        assert!(on_disk(&editor).contains("theme = \"light\""));
        end(&editor);
    }
}
