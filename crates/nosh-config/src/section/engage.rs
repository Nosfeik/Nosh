//! The engagement and the history: `secrets`, `hashes`, `engagements` and
//! `nosbar`.

use super::{Reader, Section, set, set_name};
use toml_edit::Table;

/// `secrets = `: what happens to a line with a password or a token in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Secrets {
    /// It is saved with `$NOSH_SECRET_1` where the value was.
    #[default]
    Mark,
    /// It is not saved.
    Drop,
    /// It is saved as it is.
    Keep,
}

pub const SECRETS: &[(&str, Secrets)] = &[
    ("mark", Secrets::Mark),
    ("drop", Secrets::Drop),
    ("keep", Secrets::Keep),
];

/// `hashes = `: whether a hash is one more secret.
pub const HASHES: &[(&str, bool)] = &[("hide", true), ("keep", false)];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Engage {
    pub secrets: Secrets,
    pub hashes: bool,
    /// Where the engagements are, when it is not
    /// `~/.local/share/nosh/engagements`.
    pub engagements: Option<String>,
    /// The program of the desktop bar, to tell it the target. `off` is nobody.
    pub nosbar: String,
}

impl Default for Engage {
    fn default() -> Self {
        Self {
            secrets: Secrets::Mark,
            hashes: true,
            engagements: None,
            nosbar: "~/.local/bin/nosbar".to_owned(),
        }
    }
}

impl Section for Engage {
    fn read(keys: &mut Reader<'_>, last: &Self) -> Self {
        let own = Self::default();
        let path = |text: &str| text.starts_with(['/', '~']).then(|| text.to_owned());
        Self {
            secrets: keys.name("secrets", SECRETS, last.secrets),
            hashes: keys.name("hashes", HASHES, last.hashes),
            engagements: keys.get("engagements", None, &last.engagements, |v| {
                path(v.as_str()?).map(Some)
            }),
            nosbar: keys.get("nosbar", own.nosbar, &last.nosbar, |v| {
                match v.as_str()? {
                    "off" => Some("off".to_owned()),
                    text => path(text),
                }
            }),
        }
    }

    fn write(&self, before: &Self, root: &mut Table) {
        set_name(root, "secrets", SECRETS, self.secrets, before.secrets);
        set_name(root, "hashes", HASHES, self.hashes, before.hashes);
        if self.engagements != before.engagements {
            match &self.engagements {
                Some(path) => set(root, "engagements", path.as_str()),
                None => {
                    root.remove("engagements");
                }
            }
        }
        if self.nosbar != before.nosbar {
            set(root, "nosbar", self.nosbar.as_str());
        }
    }
}
