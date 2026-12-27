//! What the design says in words and does not draw.

use nosh_config::section::{Commands, Layout, Mark, Piece};
use nosh_config::{Accent, Config, Depth, Mode, Theme};
use nosh_prompt::facts::{Changes, Folder, Git, Head, Part, Tunnel};
use nosh_prompt::scenes::scenes;
use nosh_prompt::{Canvas, Drawn, Facts, draw};

fn canvas(columns: usize) -> Canvas {
    Canvas {
        columns,
        ..Canvas::default()
    }
}

fn drawn(facts: &Facts, config: &Config, columns: usize) -> Drawn {
    let theme = Theme::new(config, Mode::Dark, Depth::True);
    draw(facts, config, &theme, &canvas(columns))
}

fn left(facts: &Facts, columns: usize) -> String {
    drawn(facts, &Config::default(), columns).left.plain()
}

fn rights(facts: &Facts, config: &Config) -> Vec<String> {
    let drawn = drawn(facts, config, 100);
    drawn.right.iter().map(|r| r.plain()).collect()
}

fn scene(name: &str) -> Facts {
    let all = scenes();
    all.into_iter().find(|s| s.name == name).unwrap().facts
}

/// `name*` is an anchor; the others can be cut to their first letter.
fn path(text: &str) -> Folder {
    let names: Vec<&str> = text.split('/').collect();
    let part = |(at, name): (usize, &&str)| {
        let anchor = at == 0 || at + 1 == names.len() || name.ends_with('*');
        let name = name.trim_end_matches('*').to_owned();
        Part {
            short: (!anchor).then(|| name.chars().take(1).collect()),
            name,
            anchor,
        }
    };
    Folder {
        parts: names.iter().enumerate().map(part).collect(),
        ..Folder::default()
    }
}

#[test]
fn the_right_side_goes_in_order() {
    let facts = Facts {
        failed: Some(130),
        took: Some(42),
        jobs: 4,
        ..scene("Con target")
    };
    let mut config = Config::default();
    assert_eq!(
        rights(&facts, &config),
        [
            "× INT  42s  10.10.14.7  10.10.11.42",
            "× INT  42s  10.10.11.42",
            "10.10.11.42"
        ]
    );
    config.prompt.mark = Mark::Logo;
    assert_eq!(
        rights(&facts, &config)[1..],
        [
            "•4  × INT  42s  10.10.11.42",
            "× INT  42s  10.10.11.42",
            "10.10.11.42"
        ]
    );
    let fallen = Facts {
        tunnel: Tunnel::Down("tun0".to_owned()),
        ..facts.clone()
    };
    config.prompt.mark = Mark::Ghost;
    assert_eq!(
        rights(&fallen, &config),
        [
            "× INT  42s  × tun0  10.10.11.42",
            "× tun0  10.10.11.42",
            "10.10.11.42"
        ]
    );
    // Beside the command, the folder shrinks before it goes.
    config.prompt.layout = Layout::Side;
    let facts = Facts {
        git: scene("En un repo").git,
        ..scene("En Exegol")
    };
    assert_eq!(
        rights(&facts, &config),
        [
            "hacking  ~/olmeca/scans  feat/impacket-creds !1  10.10.14.7  10.10.11.42",
            "hacking  ~/olmeca/scans  feat/impacket-creds !1  10.10.11.42",
            "hacking  ~/olmeca/scans  10.10.11.42",
            "hacking  scans  10.10.11.42",
            "hacking  10.10.11.42",
            "10.10.11.42"
        ]
    );
}

#[test]
fn the_pieces_are_the_ones_wanted_in_their_order() {
    let mut config = Config::default();
    config.prompt.pieces = vec![Piece::Target, Piece::Git, Piece::Dir, Piece::Result];
    let facts = Facts {
        failed: Some(2),
        git: scene("En un repo").git,
        ..scene("En Exegol")
    };
    let got = drawn(&facts, &config, 120);
    assert_eq!(
        got.left.plain(),
        "\u{f165d}  \u{f126} feat/impacket-creds !1 \u{f07c} ~/olmeca/scans ❯ "
    );
    assert_eq!(got.right[0].plain(), "10.10.11.42  × 2");
    // The machine is not one of them, but over SSH it is always said.
    for layout in [Layout::Classic, Layout::Side, Layout::Above, Layout::Below] {
        config.prompt.layout = layout;
        let got = drawn(&scene("Por SSH en la víctima"), &config, 100);
        let all = [got.above, Some(got.left), got.below];
        let all: String = all.iter().flatten().map(|t| t.plain()).collect();
        assert_eq!(
            all.matches("www-data@web01").count(),
            1,
            "{layout:?}: {all}"
        );
        assert_eq!(got.past.plain(), "❯ www-data@web01  ");
    }
}

#[test]
fn git_says_only_what_there_is() {
    let git = |head: &str, changes: Changes, stale| Facts {
        folder: path("~/app"),
        git: Some(Git {
            head: match head.strip_prefix('@') {
                Some(id) => Head::Commit(id.to_owned()),
                None => Head::Branch(head.to_owned()),
            },
            changes,
            stale,
        }),
        ..Facts::default()
    };
    let all = Changes {
        behind: 2,
        ahead: 1,
        action: Some("rebase"),
        conflicts: 1,
        staged: 2,
        changed: 3,
        untracked: 4,
        ..Changes::default()
    };
    let start = "\u{f165d}  \u{f07c} ~/app \u{f126}";
    let facts = git("main", all, true);
    assert_eq!(
        left(&facts, 120),
        format!("{start} main ↓2 ↑1 rebase ~1 +2 !3 ?4 ❯ ")
    );
    // What is not known to be true still is in gray.
    let theme = Theme::new(&Config::default(), Mode::Dark, Depth::True);
    let zsh = drawn(&facts, &Config::default(), 120)
        .left
        .zsh(&theme, true);
    assert!(
        zsh.contains("%F{#8792a8}\u{f126} main ↓2 ↑1 rebase ~1 +2 !3 ?4"),
        "{zsh}"
    );
    let none = Changes::default();
    assert_eq!(
        left(&git("@0a1b2c3d", none.clone(), false), 120),
        format!("{start} @0a1b2c3d ❯ ")
    );
    assert_eq!(
        left(
            &git("feat/a-very-long-name-that-goes-on-and-on", none, false),
            120
        ),
        format!("{start} feat/a-very-…es-on-and-on ❯ ")
    );
}

#[test]
fn a_long_path_loses_its_letters_from_the_left() {
    let facts = |text: &str| Facts {
        folder: path(text),
        ..Facts::default()
    };
    let long = facts("~/clientes/olmeca*/evidencias/web/portal/capturas");
    let shown = |columns| {
        let left = left(&long, columns);
        left.trim_start_matches(['\u{f165d}', '\u{f07c}', ' '])
            .trim_end_matches([' ', '❯'])
            .to_owned()
    };
    assert_eq!(
        shown(120),
        "~/clientes/olmeca/evidencias/web/portal/capturas"
    );
    assert_eq!(shown(90), "~/c/olmeca/e/web/portal/capturas");
    assert_eq!(shown(70), "~/c/olmeca/e/w/p/capturas");
    assert_eq!(shown(50), "capturas");
    // Short enough to stay in a narrow one.
    assert_eq!(left(&facts("~/a/b"), 50), "\u{f165d}  \u{f07c} ~/a/b ❯ ");
}

#[test]
fn there_is_always_room_to_write() {
    let name = "x".repeat(150);
    let facts = Facts {
        folder: path(&format!("~/{name}/{name}")),
        git: Some(Git {
            head: Head::Branch("feat/impacket-creds".to_owned()),
            changes: Changes::default(),
            stale: false,
        }),
        jobs: 2,
        failed: Some(1),
        ..scene("Con target")
    };
    for layout in [Layout::Classic, Layout::Side, Layout::Above, Layout::Below] {
        for mark in [Mark::Ghost, Mark::Logo, Mark::None] {
            let mut config = Config::default();
            config.prompt.layout = layout;
            config.prompt.mark = mark;
            for columns in 1..200 {
                let got = drawn(&facts, &config, columns);
                let wide = got.left.width();
                assert!(
                    wide + (columns / 3).min(24) <= columns + 5,
                    "{layout:?} {columns}: {wide}"
                );
                // A line that goes from side to side is never wider than them.
                for line in got.above.iter().chain(&got.below) {
                    assert!(
                        columns < 40 || line.width() <= columns,
                        "{layout:?} {columns}: {}",
                        line.width()
                    );
                }
            }
        }
    }
    // Hardly a window: the mark and the command.
    assert_eq!(left(&facts, 20), "\u{f165d} •• ");
    assert!(drawn(&facts, &Config::default(), 20).right.is_empty());
}

#[test]
fn root_and_its_container() {
    let mut facts = Facts {
        folder: path("/etc"),
        root: true,
        ..Facts::default()
    };
    assert_eq!(left(&facts, 80), "\u{f02a0}  \u{f07c} /etc # ");
    facts.root = false;
    facts.container = Some("kali".to_owned());
    assert_eq!(left(&facts, 80), "\u{f165d}  kali \u{f07c} /etc ❯ ");
    let mut config = Config::default();
    config.prompt.mark = Mark::Logo;
    let got = drawn(&facts, &config, 80).left.plain();
    assert_eq!(got, "\u{f1b2} kali \u{f07c} /etc ❯ ");
}

#[test]
fn a_poor_terminal() {
    let theme = Theme::new(&Config::default(), Mode::Dark, Depth::Ansi8);
    let canvas = Canvas {
        columns: 80,
        pictures: false,
        ..Canvas::default()
    };
    let facts = Facts {
        failed: Some(1),
        jobs: 1,
        ..scene("Se cayó la VPN")
    };
    let mut config = Config::default();
    for layout in [Layout::Classic, Layout::Side, Layout::Above, Layout::Below] {
        config.prompt.layout = layout;
        let got = draw(&facts, &config, &theme, &canvas);
        let lines = [
            got.above.as_ref(),
            Some(&got.left),
            got.below.as_ref(),
            Some(&got.past),
        ];
        for line in lines.into_iter().flatten().chain(&got.right) {
            assert!(line.plain().is_ascii(), "{layout:?}: {}", line.plain());
            assert!(!line.zsh(&theme, true).contains('#'), "eight colors");
        }
    }
    config.prompt.layout = Layout::Classic;
    let got = draw(&facts, &config, &theme, &canvas);
    assert_eq!(got.left.plain(), "~/olmeca/scans > ");
    assert_eq!(got.right[0].plain(), ".  x 1  x tun0  10.10.11.42");
}

#[test]
fn theirs_is_marked_when_asked_or_when_it_is_needed() {
    let facts = scene("Con target");
    let mut config = Config::default();
    let last = |config: &Config| {
        let theme = Theme::new(config, Mode::Dark, Depth::True);
        let drawn = drawn(&facts, config, 100);
        drawn.right.last().unwrap().zsh(&theme, true)
    };
    assert_eq!(last(&config), "%F{#f75e7d}%B10.10.11.42%b%f");
    config.line.commands = Commands::Marked;
    assert_eq!(last(&config), "%F{#dce2ec}%K{#482732}%B 10.10.11.42 %b%f%k");
    config.line.commands = Commands::Vivid;
    config.look.accent = Accent::parse("mono").unwrap();
    assert_eq!(last(&config), "%F{#dce2ec}%K{#44464b}%B 10.10.11.42 %b%f%k");
}
