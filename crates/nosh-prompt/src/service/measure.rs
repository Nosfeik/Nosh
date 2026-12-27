//! What the daemon takes to answer, and what each piece puts of it, without a
//! shell nor a socket: for `nosh-lab bench-prompt --all`.

use super::{Ask, Inner, Now};
use crate::git;
use crate::piece::{Around, Cost, Does, Here, kind};
use nosh_config::section::Piece;
use nosh_config::section::piece::PIECES;
use nosh_core::{Session, Shell};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

/// Millionths of a second, one for each time.
type Took = Vec<f64>;

pub struct Price {
    pub name: &'static str,
    /// It is found out apart, and the answer does not wait for it.
    pub apart: bool,
    /// What it adds to an answer, all of it: finding out and drawing.
    pub answer: Took,
    /// What it takes to find it out.
    pub find: Took,
}

fn session(home: &Path, pieces: &[&str]) -> Session {
    let mut shell = Shell {
        home: home.to_owned(),
        path: ["/usr/bin", "/bin"].map(Into::into).to_vec(),
        ..Shell::default()
    };
    let set = &mut shell.variables;
    set.insert("pieces".to_owned(), pieces.join(","));
    for name in pieces {
        set.insert(format!("piece.{name}.show"), "always".to_owned());
    }
    Session::offline(shell)
}

fn now(cwd: &Path, session: &Session) -> Now {
    let home = session.shell().home.clone();
    Now {
        place: git::find(cwd, &home, &session.shared.disk),
        ask: Ask {
            cwd: cwd.to_owned(),
            columns: 160,
            pictures: true,
            target: "10.10.11.42".to_owned(),
            engagement: "olmeca".to_owned(),
            knows: true,
            ran: true,
            took: 12_000,
            code: 1,
            ..Ask::default()
        },
        ..Now::default()
    }
}

/// The whole answer in a folder with these pieces, `rounds` times.
pub fn answer(cwd: &Path, home: &Path, pieces: &[&str], rounds: usize) -> Took {
    let (inner, session) = (Arc::new(Inner::default()), session(home, pieces));
    let mut now = now(cwd, &session);
    let mut took = Vec::with_capacity(rounds);
    // The first ones read the files, and the slow pieces have not ended.
    for round in 0..rounds + 20 {
        let start = Instant::now();
        inner.fields(&mut now, &session, true);
        let one = start.elapsed().as_secs_f64() * 1e6;
        if round >= 20 {
            took.push(one);
        } else {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    took
}

/// Each piece there is, by itself.
pub fn pieces(cwd: &Path, home: &Path, rounds: usize) -> Vec<Price> {
    let middle = |mut took: Took| {
        took.sort_by(f64::total_cmp);
        took.get(took.len() / 2).copied().unwrap_or_default()
    };
    let nothing = middle(answer(cwd, home, &[], rounds));
    let price = |(name, piece): &(&'static str, Piece)| {
        let kind = kind(*piece);
        let session = session(home, &[name]);
        let config = session.config();
        let here = Arc::new(Here {
            cwd: cwd.to_owned(),
            home: home.to_owned(),
            path: session.shell().path.clone(),
            ran: Some(12_000),
            slow: config.prompt.slow,
            shared: session.shared.clone(),
            files: Arc::default(),
        });
        let find = match kind.does {
            Does::Draw(_) => Vec::new(),
            Does::Find(find) => (0..rounds)
                .map(|_| {
                    let vars = std::collections::BTreeMap::new();
                    let own = config.prompt.of(*piece);
                    let around = Around::new(&here, kind, &vars, own, true);
                    let start = Instant::now();
                    find(&around);
                    start.elapsed().as_secs_f64() * 1e6
                })
                .collect(),
        };
        Price {
            name,
            apart: matches!(kind.cost, Cost::Slow { .. }),
            answer: answer(cwd, home, &[name], rounds)
                .into_iter()
                .map(|took| took - nothing)
                .collect(),
            find,
        }
    };
    PIECES.iter().map(price).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::piece::Said;
    use std::time::Duration;

    #[test]
    fn every_piece_has_its_price() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let all = pieces(here, Path::new("/"), 3);
        assert_eq!(all.len(), PIECES.len());
        assert!(all.iter().all(|p| p.answer.len() == 3));
        assert!(all.iter().any(|p| p.apart && p.find.len() == 3));
    }

    /// In another folder, a slow piece says what it said for a moment and not
    /// for as long as it takes.
    #[test]
    fn what_was_of_another_folder_goes() {
        let session = session(Path::new("/"), &["python"]);
        let says = |fields: &[Vec<u8>]| {
            let text = fields.concat();
            String::from_utf8_lossy(&text).contains("of before")
        };
        for (ago, there) in [(0, true), (150, false)] {
            // Nobody has asked it anything yet: it does not know.
            let inner = Arc::new(Inner::default());
            let mut now = now(Path::new("/etc"), &session);
            now.said.insert(Piece::Python, Said::new("of before"));
            now.since = Instant::now().checked_sub(Duration::from_millis(ago));
            let fields = inner.fields(&mut now, &session, true);
            assert_eq!(says(&fields), there, "{ago}");
            assert_eq!(now.holding, there);
        }
    }
}
