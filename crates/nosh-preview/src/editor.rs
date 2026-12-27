//! The settings while they are being changed.

use nosh_config::section::{Commands, Piece, prompt};
use nosh_config::{Accent, Config, File, Store};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The two pages of the window, and the keys of each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Page {
    #[default]
    Shape,
    Color,
}

const SHAPE: &[&str] = &["layout", "pieces", "mark", "past", "spacing"];
const LOOK: &[&str] = &["theme", "accent", "mine", "error"];
const LINE: &[&str] = &["commands"];

/// `accent = `, in the order they are offered: the name in the file, and the
/// one that is said.
pub const ACCENTS: &[(&str, &str)] = &[
    ("nosbar", "nosbar"),
    ("wallpaper", "fondo"),
    ("mono", "mono"),
    ("blue", "azul"),
    ("teal", "turquesa"),
    ("green", "verde"),
    ("yellow", "amarillo"),
    ("orange", "naranja"),
    ("red", "rojo"),
    ("pink", "rosa"),
    ("purple", "morado"),
    ("slate", "pizarra"),
];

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
    order: Vec<Piece>,
}

/// Every change goes to the file at once. The file is read again before each
/// one, so that what somebody else wrote in the meantime is not lost.
pub struct Editor {
    path: PathBuf,
    file: File,
    order: Vec<Piece>,
    steps: Vec<Step>,
    trouble: Option<Trouble>,
}

const UNDO: usize = 200;

impl Editor {
    pub fn new(file: File) -> Self {
        Self {
            path: file.path().to_owned(),
            order: arrange(&file.config().prompt.pieces),
            file,
            steps: Vec::new(),
            trouble: None,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn config(&self) -> &Config {
        self.file.config()
    }

    /// The six pieces, also those that are out, each in its place.
    pub fn order(&self) -> &[Piece] {
        &self.order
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

    /// Changes something and writes it. `false` when it could not be.
    pub fn choose(&mut self, change: impl FnOnce(&mut Config)) -> bool {
        let order = self.order.clone();
        self.edit(order, |file| file.choose(change))
    }

    /// Takes a piece out, or puts it back in its place.
    pub fn toggle(&mut self, piece: Piece) -> bool {
        let on = self.config().prompt.pieces.clone();
        let pieces = self.kept(&self.order, |p| on.contains(&p) != (p == piece));
        self.choose(|c| c.prompt.pieces = pieces)
    }

    fn kept(&self, order: &[Piece], keep: impl Fn(Piece) -> bool) -> Vec<Piece> {
        order.iter().copied().filter(|p| keep(*p)).collect()
    }

    /// Puts a piece in another place among the six.
    pub fn place(&mut self, piece: Piece, to: usize) -> bool {
        let Some(from) = self.order.iter().position(|p| *p == piece) else {
            return false;
        };
        let mut order = self.order.clone();
        order.remove(from);
        order.insert(to.min(order.len()), piece);
        if order == self.order {
            return false;
        }
        let on = self.config().prompt.pieces.clone();
        let pieces = self.kept(&order, |p| on.contains(&p));
        self.edit(order, |file| file.choose(|c| c.prompt.pieces = pieces))
    }

    /// Moves a piece one place back or forward.
    pub fn shift(&mut self, piece: Piece, forward: bool) -> bool {
        let Some(at) = self.order.iter().position(|p| *p == piece) else {
            return false;
        };
        match (forward, at) {
            (false, 0) => false,
            (false, _) => self.place(piece, at - 1),
            (true, _) => self.place(piece, at + 1),
        }
    }

    /// Whether a page has something that is not nosh's own.
    pub fn changed(&self, page: Page) -> bool {
        let (now, own) = (self.config(), Config::default());
        match page {
            Page::Shape => {
                // Only the file has `slow`: the page does not touch it.
                let mut prompt = now.prompt.clone();
                prompt.slow = own.prompt.slow;
                prompt != own.prompt || self.order != arrange(&own.prompt.pieces)
            }
            Page::Color => now.look != own.look || now.line.commands != Commands::default(),
        }
    }

    /// Back to nosh's own values in a page.
    pub fn reset(&mut self, page: Page) -> bool {
        if !self.changed(page) {
            return false;
        }
        match page {
            Page::Shape => self.edit(arrange(&Config::default().prompt.pieces), |file| {
                file.restore(|c| &mut c.prompt, SHAPE);
            }),
            Page::Color => self.edit(self.order.clone(), |file| {
                file.restore(|c| &mut c.look, LOOK);
                file.restore(|c| &mut c.line, LINE);
            }),
        }
    }

    /// Back to nosh's own values in everything the window can change, and in
    /// `slow`. What is written by hand (`[styles]`) stays.
    pub fn reset_all(&mut self) -> bool {
        self.edit(arrange(&Config::default().prompt.pieces), |file| {
            file.restore(|c| &mut c.prompt, SHAPE);
            file.restore(|c| &mut c.prompt, &["slow"]);
            file.restore(|c| &mut c.look, LOOK);
            file.restore(|c| &mut c.line, LINE);
        })
    }

    /// Undoes the last change. `false` when there is none left.
    pub fn undo(&mut self) -> bool {
        let Some(step) = self.steps.pop() else {
            return false;
        };
        let done = match File::open(&self.path) {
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
        };
        if done {
            self.order = step.order;
        }
        done
    }

    /// Reads the file again. `true` when something in it is different.
    pub fn reload(&mut self) -> bool {
        let before = self.trouble.clone();
        match File::open(&self.path) {
            Ok(file) => {
                let changed = file.config() != self.config();
                self.file = file;
                self.trouble = None;
                self.follow();
                changed || before.is_some()
            }
            Err(problem) => {
                self.trouble = Some(trouble(&problem));
                before != self.trouble
            }
        }
    }

    /// Keeps the order of the pieces that are out, unless the file has
    /// another one for those that are in.
    fn follow(&mut self) {
        let pieces = &self.config().prompt.pieces;
        let now = self.kept(&self.order, |p| pieces.contains(&p));
        if now != *pieces {
            self.order = arrange(pieces);
        }
    }

    fn edit(&mut self, order: Vec<Piece>, change: impl FnOnce(&mut File)) -> bool {
        let mut file = match File::open(&self.path) {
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
        let same = before == after;
        if same && order == self.order {
            return false;
        }
        // Writing puts the pieces in the order of the file.
        let old = self.order.clone();
        if !same && !self.write(file) {
            return false;
        }
        self.order = order;
        self.steps.push(Step {
            text: [before, after],
            config,
            order: old,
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
                self.follow();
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
    each!(prompt.layout prompt.pieces prompt.mark prompt.past prompt.spacing prompt.slow
        look.theme look.accent look.mine look.error line.commands);
}

fn trouble(problem: &nosh_config::Problem) -> Trouble {
    Trouble {
        line: problem.line,
        reason: problem.reason.clone(),
    }
}

/// The six pieces: those that are in, in their order, and each one that is
/// out after the one it goes after when nobody has moved anything.
pub fn arrange(pieces: &[Piece]) -> Vec<Piece> {
    let mut order: Vec<Piece> = Vec::new();
    for piece in pieces {
        if !order.contains(piece) {
            order.push(*piece);
        }
    }
    let own: Vec<Piece> = prompt::PIECES.iter().map(|p| p.1).collect();
    for (at, piece) in own.iter().enumerate() {
        if order.contains(piece) {
            continue;
        }
        let before = own[..at]
            .iter()
            .rev()
            .find_map(|p| order.iter().position(|o| o == p));
        order.insert(before.map_or(0, |b| b + 1), *piece);
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;
    use nosh_config::Mode;
    use nosh_config::section::{Layout, Mark, Past};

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
    fn pieces_that_are_out_have_a_place() {
        use Piece::{Dir, Git, Machine, Result, Target, Vpn};
        let all = [Result, Machine, Dir, Git, Vpn, Target];
        assert_eq!(arrange(&all), all);
        assert_eq!(arrange(&[]), all);
        assert_eq!(arrange(&[Machine, Dir, Git]), all);
        assert_eq!(
            arrange(&[Target, Dir]),
            [Result, Machine, Target, Dir, Git, Vpn]
        );
        assert_eq!(arrange(&[Dir, Dir]).len(), 6);
    }

    #[test]
    fn a_piece_goes_and_comes_back() {
        let mut editor = editor("piece", "");
        assert!(editor.toggle(Piece::Git));
        let text = "pieces = [\"result\", \"machine\", \"dir\", \"vpn\", \"target\"]\n";
        assert_eq!(on_disk(&editor), text);
        assert_eq!(editor.order()[3], Piece::Git);
        assert!(editor.shift(Piece::Git, true));
        assert_eq!(editor.order()[4], Piece::Git);
        assert_eq!(on_disk(&editor), text, "it is out: nothing to write");
        assert!(editor.toggle(Piece::Git));
        assert!(on_disk(&editor).contains("\"vpn\", \"git\", \"target\""));
        assert!(editor.undo() && editor.undo());
        assert_eq!(editor.order()[3], Piece::Git);
        assert!(editor.undo());
        assert_eq!(on_disk(&editor), "");
        assert!(!editor.undo());
        for piece in arrange(&[]) {
            editor.toggle(piece);
        }
        assert_eq!(on_disk(&editor), "pieces = []\n");
        assert!(editor.undo() && editor.shift(Piece::Result, true));
        assert!(editor.undo());
        assert_eq!(editor.order(), arrange(&[]), "the order goes back too");
        assert!(!editor.shift(Piece::Result, false));
        assert!(!editor.shift(Piece::Target, true));
        end(&editor);
    }

    #[test]
    fn each_page_goes_back_by_itself() {
        let text = "# Mine.\nslow = 3\nmark = \"logo\"\naccent = \"blue\"\nelse = 1\n";
        let mut editor = editor("reset", text);
        assert!(editor.changed(Page::Shape) && editor.changed(Page::Color));
        assert!(editor.reset(Page::Shape));
        assert_eq!(
            on_disk(&editor),
            "# Mine.\nslow = 3\naccent = \"blue\"\nelse = 1\n"
        );
        assert!(!editor.changed(Page::Shape) && !editor.reset(Page::Shape));
        assert!(editor.reset(Page::Color));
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
