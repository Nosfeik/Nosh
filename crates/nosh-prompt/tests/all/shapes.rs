//! The shapes a prompt can have, and what the settings change of a piece.

use nosh_config::section::piece::{Own, Piece, Side};
use nosh_config::section::shape::{
    CHARSET, Charset, ENDS, FILL, FRAME, Fill, Frame, GAP, Gap, ICONS, Icons, JOINT, Joint, LAYOUT,
    Layout, ROWS, Reshape, Rows, SIDES, SIGN, Sides, Sign,
};
use nosh_config::section::{Mark, Prompt, Typed};
use nosh_config::{Config, Depth, Mode, Theme};
use nosh_prompt::piece::{Said, State, kind, samples};
use nosh_prompt::scenes::scenes;
use nosh_prompt::text::Clock;
use nosh_prompt::{Canvas, Drawn, Facts, draw};

fn scene(name: &str) -> Facts {
    let all = scenes();
    all.into_iter().find(|s| s.name == name).unwrap().facts
}

fn drawn(facts: &Facts, prompt: &Prompt, columns: usize) -> (Drawn, Theme) {
    let config = Config {
        prompt: prompt.clone(),
        ..Config::default()
    };
    let theme = Theme::new(&config, Mode::Dark, Depth::True);
    let canvas = Canvas {
        columns,
        ..Canvas::default()
    };
    (draw(facts, &config, &theme, &canvas), theme)
}

fn plain(facts: &Facts, prompt: &Prompt, columns: usize) -> Vec<String> {
    let (drawn, _) = drawn(facts, prompt, columns);
    let mut rows: Vec<String> = drawn.above.iter().map(|t| t.plain()).collect();
    rows.push(drawn.left.plain());
    rows.extend(drawn.right.iter().map(|t| t.plain()));
    rows.extend(drawn.below.iter().map(|t| t.plain()));
    rows
}

fn layout(layout: Layout, reshape: Reshape) -> Prompt {
    Prompt {
        layout,
        reshape,
        ..Prompt::default()
    }
}

/// Everything there is to say, by every piece.
fn full() -> Facts {
    Facts {
        failed: Some(130),
        took: Some(4000),
        jobs: 5,
        git: scene("En un repo").git,
        said: samples(),
        ..scene("En Exegol")
    }
}

#[test]
fn every_shape_fits() {
    let all: Vec<Piece> = nosh_config::section::piece::PIECES
        .iter()
        .map(|p| p.1)
        .collect();
    let facts = [full(), scene("Por SSH en la víctima"), scene("Nada puesto")];
    let mut turn = 0;
    // The shape is said whole: of the layout only its name is left.
    for (name, preset) in LAYOUT.iter().step_by(5) {
        for (_, rows) in ROWS {
            for (_, fill) in FILL {
                for (_, joint) in JOINT {
                    // The rest go round, so that each is seen with many.
                    turn += 1;
                    let reshape = Reshape {
                        rows: Some(*rows),
                        fill: Some(*fill),
                        joint: Some(*joint),
                        ends: Some(ENDS[turn % ENDS.len()].1),
                        frame: Some(FRAME[turn / 2 % FRAME.len()].1),
                        gap: Some(GAP[turn / 3 % GAP.len()].1),
                        sides: Some(SIDES[turn / 5 % SIDES.len()].1),
                        sign: Some(SIGN[turn / 7 % SIGN.len()].1),
                        icons: Some(ICONS[turn / 11 % ICONS.len()].1),
                        words: Some(turn % 13 == 0),
                    };
                    let mut prompt = layout(*preset, reshape);
                    prompt.pieces.clone_from(&all);
                    prompt.charset = CHARSET[turn / 3 % CHARSET.len()].1;
                    for facts in &facts {
                        for columns in [1, 10, 24, 40, 59, 80, 120, 200] {
                            let (got, _) = drawn(facts, &prompt, columns);
                            let what = format!("{name} {columns} {reshape:?}");
                            for line in got.above.iter().chain(&got.below) {
                                // The target and the machine never go.
                                assert!(columns < 80 || line.width() <= columns, "{what}");
                            }
                            assert!(
                                columns < 80 || got.at() + (columns / 3).min(24) <= columns,
                                "{what}: {}",
                                got.at()
                            );
                            let widths: Vec<usize> = got.right.iter().map(|r| r.width()).collect();
                            assert!(widths.is_sorted_by(|a, b| a >= b), "{what}: {widths:?}");
                            if prompt.charset == Charset::Ascii {
                                // Of git, and of the words, which are Spanish.
                                let git = |text: &str| text.replace(['↑', '↓', '…', 'ó'], "");
                                let mut lines = got.right.iter().chain([&got.left]);
                                assert!(lines.all(|t| git(&t.plain()).is_ascii()), "{what}");
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn islands() {
    let mut prompt = layout(Layout::Islands, Reshape::default());
    let rows = plain(&scene("Falló"), &prompt, 80);
    let left = "\u{f165d}  \u{e0b6}\u{f07c} ~/olmeca/scans\u{e0b4}";
    let right = "\u{e0b6}× 1\u{e0b4} \u{e0b6}\u{f0582} 10.10.14.7\u{e0b4} \u{e0b6}\u{f04fe} 10.10.11.42\u{e0b4}";
    assert!(
        rows[0].starts_with(left) && rows[0].ends_with(right),
        "{rows:?}"
    );
    assert_eq!(rows[1..], ["❯ "]);
    // What is wrong is over its color, and theirs over a shade of the accent.
    let (got, theme) = drawn(&scene("Falló"), &prompt, 80);
    let above = got.above.unwrap().zsh(&theme, true);
    assert!(above.contains("%K{#f2b036}%B× 1"), "{above}");
    assert!(
        above.contains("%K{#482732}%B\u{f04fe} 10.10.11.42"),
        "{above}"
    );
    assert!(above.contains("%F{#2a2d35}\u{e0b6}"), "{above}");

    // What matters less goes first.
    let mut facts = full();
    facts.jobs = 0;
    prompt.pieces.extend([Piece::Time, Piece::Python]);
    let rows = plain(&facts, &prompt, 100);
    assert!(
        !rows[0].contains("14:32") && rows[0].contains("INT"),
        "{rows:?}"
    );
    let rows = plain(&facts, &prompt, 60);
    assert!(
        rows[0].contains("10.10.11.42") && !rows[0].contains("3.13"),
        "{rows:?}"
    );
}

#[test]
fn a_line_of_its_own_with_a_frame() {
    let reshape = Reshape {
        rows: Some(Rows::Above),
        fill: Some(Fill::Solid),
        joint: Some(Joint::Point),
        frame: Some(Frame::Both),
        gap: Some(Gap::Line),
        sign: Some(Sign::Arrow),
        icons: Some(Icons::None),
        ..Reshape::default()
    };
    let mut prompt = layout(Layout::Classic, reshape);
    prompt.mark = Mark::None;
    let facts = scene("En un repo");
    let (got, theme) = drawn(&facts, &prompt, 70);
    let above = got.above.unwrap();
    assert_eq!(above.width(), 70);
    let text = above.plain();
    assert!(
        text.starts_with("╭─  ~/Dev/nosh/crates \u{e0b0} feat/impacket-creds !1  ────"),
        "{text}"
    );
    assert!(text.ends_with("─────╮"), "{text}");
    assert_eq!(
        (got.left.plain(), got.right[0].plain()),
        ("╰─ ❯ ".into(), " ─╯".into())
    );
    // The joint has the color of what it leaves over that of what comes.
    let zsh = above.zsh(&theme, true);
    let joint = zsh.split('\u{e0b0}').next().unwrap();
    assert!(joint.contains("%K{#60a5fa}"), "{joint}");
}

#[test]
fn what_the_settings_say_of_a_piece() {
    let mut prompt = Prompt::default();
    let mut own = |piece: Piece, key: &str, value: &str| {
        prompt
            .own
            .entry(piece)
            .or_insert_with(Own::default)
            .set(key, Some(value));
    };
    own(Piece::Target, "like.10.10.*", "mine bold");
    own(Piece::Target, "like.10.10.11.*", "#ff8800");
    own(Piece::Vpn, "icon", "V");
    own(Piece::Vpn, "color", "bg=box text");
    own(Piece::Vpn, "wrong", "underline #00ff00");
    own(Piece::Git, "side", "right");
    own(Piece::Dir, "icon", "");
    own(Piece::Dir, "word", "at");
    let facts = Facts {
        git: scene("En un repo").git,
        ..scene("Con target")
    };
    let (got, theme) = drawn(&facts, &prompt, 120);
    assert_eq!(got.left.plain(), "\u{f165d}  at ~/olmeca/scans ❯ ");
    let right = got.right[0].plain();
    assert_eq!(
        right,
        "\u{f126} feat/impacket-creds !1  V 10.10.14.7  10.10.11.42"
    );
    let right = got.right[0].zsh(&theme, true);
    assert!(right.contains("%F{#ff8800}%B10.10.11.42"), "{right}");
    assert!(
        right.contains("%F{#dce2ec}%K{#2a2d35}V 10.10.14.7"),
        "{right}"
    );
    let (got, theme) = drawn(&scene("Se cayó la VPN"), &prompt, 120);
    let right = got.right[0].zsh(&theme, true);
    assert!(right.contains("%F{#00ff00}%BV × tun0"), "{right}");
}

#[test]
fn a_piece_that_comes_and_goes_never_moves_the_command() {
    let mut prompt = Prompt::default();
    prompt.pieces.push(Piece::Python);
    let own = prompt.own.entry(Piece::Python).or_default();
    own.set("side", Some("left"));
    let mut facts = scene("Con target");
    facts.said.insert(Piece::Python, Said::new("3.13"));
    assert!(plain(&facts, &prompt, 120)[0].contains("3.13"));
    let own = prompt.own.entry(Piece::Python).or_default();
    own.set("with", Some("pip,python"));
    let rows = plain(&facts, &prompt, 120);
    assert!(
        !rows[0].contains("3.13") && rows[1].contains("3.13"),
        "{rows:?}"
    );
    // It is not for this line.
    facts.hidden.insert(Piece::Python);
    assert!(!plain(&facts, &prompt, 120).concat().contains("3.13"));
    assert_eq!(prompt.side(Piece::Python), Some(Side::Left));
}

#[test]
fn beside_the_command_when_the_rest_is_over_it() {
    let mut prompt = layout(Layout::Islands, Reshape::default());
    prompt.pieces.push(Piece::Time);
    prompt
        .own
        .entry(Piece::Time)
        .or_default()
        .set("side", Some("beside"));
    let mut facts = scene("Con target");
    facts
        .said
        .insert(Piece::Time, Said::clock(Clock::DaySeconds));
    let rows = plain(&facts, &prompt, 80);
    assert!(!rows[0].contains("14:32"), "{rows:?}");
    assert_eq!(rows[1..], ["❯ ", "\u{e0b6}\u{f017} 14:32:07\u{e0b4}"]);
    // The hour is zsh's.
    let (got, theme) = drawn(&facts, &prompt, 80);
    assert!(got.right[0].zsh(&theme, true).contains("%D{%H:%M:%S}"));
}

#[test]
fn a_state_has_its_color() {
    let mut prompt = layout(Layout::Side, Reshape::default());
    prompt.pieces = vec![Piece::Python];
    prompt
        .own
        .entry(Piece::Python)
        .or_default()
        .set("attention", Some("#123456"));
    for (state, color) in [
        (State::Wrong, "%F{#f2b036}%B"),
        (State::Attention, "%F{#123456}"),
    ] {
        let said = Said::new("3.13").state(state);
        let facts = Facts {
            said: [(Piece::Python, said)].into(),
            ..Facts::default()
        };
        let (got, theme) = drawn(&facts, &prompt, 80);
        let text = got.right[0].zsh(&theme, true);
        assert!(text.contains(&format!("{color}py 3.13")), "{text}");
    }
    let sides = Reshape {
        sides: Some(Sides::Left),
        ..Reshape::default()
    };
    let mut prompt = layout(Layout::Classic, sides);
    prompt.pieces = vec![Piece::Target, Piece::Dir];
    let rows = plain(&scene("Con target"), &prompt, 100);
    assert_eq!(rows, ["\u{f165d}  10.10.11.42 \u{f07c} ~/olmeca/scans ❯ "]);
}

/// The address of the tunnel beside the folder, and the target at the right.
#[test]
fn the_tunnel_at_the_left() {
    let mut prompt = Prompt::default();
    let left = vec![Piece::Machine, Piece::Dir, Piece::Vpn, Piece::Git];
    prompt.lists.set(Side::Left, Some(left));
    let repo = Facts {
        git: scene("En un repo").git,
        ..scene("Con target")
    };
    let rows = plain(&repo, &prompt, 100);
    let start =
        "\u{f165d}  \u{f07c} ~/olmeca/scans \u{f0582} 10.10.14.7 \u{f126} feat/impacket-creds";
    assert!(rows[0].starts_with(start), "{rows:?}");
    assert_eq!(rows[1..], ["10.10.11.42"]);
    // Without a tunnel there is nothing, not even its place.
    let rows = plain(&scene("Nada puesto"), &prompt, 100);
    assert_eq!(rows[0], "\u{f165d}  \u{f015} ~ ❯ ");
    // In little room the address goes before the branch, and the folder last.
    let mut alone = repo.clone();
    alone.target = None;
    let rows = plain(&alone, &prompt, 74);
    assert!(
        rows[0].contains("scans \u{f126} feat") && !rows[0].contains("10.10.14"),
        "{rows:?}"
    );
    let rows = plain(&repo, &prompt, 46);
    assert_eq!(rows[0], "\u{f165d}  \u{f07c} scans ❯ ");
    // Every layout has it at its left, and room to write.
    for (name, preset) in LAYOUT {
        prompt.layout = *preset;
        for columns in [60, 80, 100, 140] {
            let rows = plain(&scene("Con target"), &prompt, columns);
            let (got, _) = drawn(&scene("Con target"), &prompt, columns);
            assert!(got.at() + 20 <= columns, "{name}");
            let row = rows.iter().find(|r| r.contains("10.10.14.7"));
            if columns >= 80 {
                let row = row.unwrap_or_else(|| panic!("{name} {columns}: {rows:?}"));
                assert!(row.find("scans") < row.find("10.10.14.7"), "{name}: {row}");
                assert!(!row.ends_with("10.10.14.7"), "{name}: {row}");
            }
        }
    }
    // It went away, and one does not want to be told.
    let own = prompt.own.entry(Piece::Vpn).or_default();
    own.set("fallen", Some("false"));
    let rows = plain(&scene("Se cayó la VPN"), &prompt, 100);
    assert!(!rows.concat().contains("tun0"), "{rows:?}");
}

#[test]
fn before_the_command_in_its_own_line() {
    let mut prompt = layout(Layout::Islands, Reshape::default());
    prompt.lists.set(Side::Before, Some(vec![Piece::Vpn]));
    let rows = plain(&scene("Con target"), &prompt, 80);
    assert_eq!(rows[1], "\u{e0b6}\u{f0582} 10.10.14.7\u{e0b4} ❯ ");
    assert!(!rows[0].contains("10.10.14.7"), "{rows:?}");
    // In a single line it is the left.
    prompt.layout = Layout::Classic;
    assert!(plain(&scene("Con target"), &prompt, 100)[0].contains("10.10.14.7 ❯"));
}

/// The lines of a situation as they are read, with the fullest right side.
fn seen(name: &str, prompt: &Prompt, columns: usize) -> Vec<String> {
    let (drawn, _) = drawn(&scene(name), prompt, columns);
    let mut rows: Vec<String> = drawn
        .above
        .iter()
        .flat_map(|t| t.lines().map(|line| line.plain()).collect::<Vec<_>>())
        .collect();
    rows.push(drawn.left.plain());
    rows
}

#[test]
fn each_look_in_a_line() {
    for (look, name, want) in [
        (
            Layout::Trail,
            "Falló",
            "\u{f165d}  \u{f07c} ~/olmeca/scans · · · · · · · × 1 · 10.10.14.7 · 10.10.11.42",
        ),
        (
            Layout::Rail,
            "En un repo",
            "▌ \u{f165d}  \u{f07c} ~/Dev/nosh/crates  \u{f126} feat/impacket-creds !1",
        ),
        (
            Layout::Crypt,
            "Falló",
            "╭─ \u{f165d}  \u{f07c} ~/olmeca/scans ───── × 1 ── 10.10.14.7 ── 10.10.11.42 ─╮",
        ),
        (
            Layout::Crypt,
            "Root",
            "╭─ \u{f02a0}  \u{f07c} /etc ──────────────────────────────────────────────────╮",
        ),
        (
            Layout::Ribbon,
            "En un repo",
            "\u{f165d}  \u{e0ba} \u{f07c} ~/Dev/nosh/crates \u{e0bc} \u{f126} feat/impacket-creds !1 \u{e0bc}",
        ),
    ] {
        let rows = seen(name, &layout(look, Reshape::default()), 64);
        assert_eq!(rows[0], want, "{look:?}");
        assert!(rows[1].ends_with("❯ ") || rows[1].ends_with("# "));
    }
    let whisper = seen("Falló", &layout(Layout::Whisper, Reshape::default()), 80);
    assert!(whisper[0].starts_with("\u{f165d}  en ~/olmeca/scans  "));
    assert!(whisper[0].ends_with("  × 1  desde 10.10.14.7  contra 10.10.11.42"));
    let mist = |columns| {
        seen(
            "Con target",
            &layout(Layout::Mist, Reshape::default()),
            columns,
        )
    };
    assert_eq!(mist(120), ["\u{f165d}  ░▒▓ \u{f07c} ~/olmeca/scans ▓▒░ ❯ "]);
    // In less room it takes less to fade.
    assert_eq!(mist(80), ["\u{f165d}  ▒ \u{f07c} ~/olmeca/scans ▒ ❯ "]);
}

#[test]
fn a_rule_over_the_prompt() {
    let rule = |preset| {
        let frame = Some(Frame::Rule);
        layout(
            preset,
            Reshape {
                frame,
                ..Reshape::default()
            },
        )
    };
    let line = "─".repeat(80);
    let rows = seen("Con target", &rule(Layout::Classic), 80);
    assert_eq!(rows, [&line, "\u{f165d}  \u{f07c} ~/olmeca/scans ❯ "]);
    let rows = seen("Con target", &rule(Layout::Trail), 80);
    assert_eq!((rows.len(), &rows[0], rows[2].as_str()), (3, &line, "❯ "));
    // zsh gets it as two lines, each as wide as the window.
    let (got, theme) = drawn(&scene("Con target"), &rule(Layout::Trail), 80);
    let above = got.above.unwrap();
    assert_eq!(above.width(), 80);
    assert_eq!(above.zsh(&theme, true).matches('\n').count(), 1);
    // Under the command there is no place for it.
    let (got, _) = drawn(&scene("Con target"), &rule(Layout::Below), 80);
    assert_eq!(got.above, None);
}

#[test]
fn an_icon_for_each_class() {
    let mut prompt = layout(Layout::Rail, Reshape::default());
    let own = prompt.own.entry(Piece::Dir).or_default();
    own.set("icon", Some("D"));
    own.set("icons.~/olmeca*", Some("O"));
    own.set("icons.*/scans", Some(""));
    let own = prompt.own.entry(Piece::Target).or_default();
    own.set("icons.10.10.*", Some("L"));
    let rows = seen("Con target", &prompt, 100);
    assert!(rows[0].contains("O ~/olmeca/scans") && rows[0].contains("L 10.10.11.42"));
    let rows = seen("Root", &prompt, 100);
    assert!(rows[0].contains("D /etc"), "{rows:?}");
    let text = "[piece.dir.icons]\n\"~/clientes/*\" = \"C\"\n";
    let file = nosh_config::File::of(std::path::Path::new("/nowhere/x"), text).unwrap();
    assert_eq!(
        (
            file.problems().len(),
            nosh_prompt::piece::check(&file).len()
        ),
        (0, 0)
    );
    let dir = file.config().prompt.of(Piece::Dir).unwrap();
    assert_eq!(dir.get("icons.~/clientes/*"), Some("C"));
}

/// The backgrounds of a prompt, one by one.
fn grounds(text: &str) -> Vec<String> {
    let after = |part: &str| part.split('}').next().map(str::to_owned);
    text.split("%K{").skip(1).filter_map(after).collect()
}

#[test]
fn with_few_colors_every_look_can_be_read() {
    for (mode, depth) in [
        (Mode::Ansi, Depth::True),
        (Mode::Dark, Depth::Ansi16),
        (Mode::Light, Depth::Ansi8),
        (Mode::Dark, Depth::None),
    ] {
        for (name, preset) in LAYOUT {
            let mut config = Config::default();
            config.prompt.layout = *preset;
            let theme = Theme::new(&config, mode, depth);
            for scene in scenes() {
                let got = draw(&scene.facts, &config, &theme, &Canvas::default());
                for text in got.above.iter().chain([&got.left]).chain(got.right.first()) {
                    let zsh = text.zsh(&theme, true);
                    let what = format!("{name} {mode:?} {depth:?} {}: {zsh}", scene.name);
                    let solid = matches!(preset, Layout::Ribbon | Layout::Mist);
                    // Without a quiet background: only the full ones have any.
                    let marked = theme.palette.marked;
                    assert!(solid && depth != Depth::None || marked || grounds(&zsh).is_empty());
                    assert!(
                        grounds(&zsh).iter().all(|k| k.parse::<u8>().is_ok()),
                        "{what}"
                    );
                    if depth == Depth::None {
                        assert!(!zsh.contains("%F{"), "{what}");
                    }
                }
            }
        }
    }
    let config = Config {
        prompt: layout(Layout::Islands, Reshape::default()),
        ..Config::default()
    };
    let theme = Theme::new(&config, Mode::Ansi, Depth::True);
    for (charset, want) in [
        (Charset::Nerd, "\u{e0b7}\u{f07c} ~/olmeca/scans\u{e0b5}"),
        (Charset::Unicode, "(~/olmeca/scans)"),
        (Charset::Ascii, "(~/olmeca/scans)"),
    ] {
        let mut config = config.clone();
        config.prompt.charset = charset;
        let got = draw(&scene("Falló"), &config, &theme, &Canvas::default());
        let text = got.above.unwrap().plain();
        assert!(text.contains(want), "{text}");
    }
}

#[test]
fn who_asks_for_ascii_gets_only_that() {
    let mut facts = full();
    let git = facts.git.as_mut().unwrap();
    (git.changes.ahead, git.changes.behind) = (2, 1);
    for (name, preset) in LAYOUT {
        for (_, frame) in FRAME {
            let frame = Some(*frame);
            let words = Some(false);
            let reshape = Reshape {
                frame,
                words,
                ..Reshape::default()
            };
            let mut prompt = layout(*preset, reshape);
            prompt.charset = Charset::Ascii;
            for columns in [60, 80, 120] {
                for text in plain(&facts, &prompt, columns) {
                    assert!(text.is_ascii(), "{name} {frame:?}: {text}");
                }
            }
        }
    }
}

/// The font of before version 3 has other places for these, and nothing in
/// the private planes: looked up in the tables of one.
#[test]
fn an_old_font_gets_only_its_own_places() {
    for (_, preset) in LAYOUT {
        let mut prompt = layout(*preset, Reshape::default());
        prompt.charset = Charset::Nerd2;
        for scene in scenes() {
            for text in plain(&scene.facts, &prompt, 100) {
                assert!(text.chars().all(|c| u32::from(c) < 0x10000), "{text}");
            }
        }
    }
}

#[test]
fn in_a_full_look_theirs_is_not_taken_for_mine() {
    let mut config = Config {
        prompt: layout(Layout::Mist, Reshape::default()),
        ..Config::default()
    };
    config.look.accent = nosh_config::Accent::Named("blue");
    let theme = Theme::new(&config, Mode::Dark, Depth::True);
    let canvas = Canvas::default();
    let got = draw(&scene("Por SSH en la víctima"), &config, &theme, &canvas);
    // Who one is over SSH has its own, and gold, which is theirs in the line.
    assert!(got.left.plain().contains("▒ www-data@web01 ▒"));
    let left = got.left.zsh(&theme, true);
    assert_eq!(grounds(&left), ["#fab550", "#60a5fa"], "{left}");
    // A green accent takes the color of the changes in git, and it is not
    // left in black.
    config.look.accent = nosh_config::Accent::Named("green");
    let theme = Theme::new(&config, Mode::Light, Depth::True);
    let got = draw(&scene("En un repo"), &config, &theme, &canvas);
    assert_eq!(grounds(&got.left.zsh(&theme, true)), ["#2563cf", "#1e4a94"]);
}

#[test]
fn the_folder_shrinks_before_the_branch_goes() {
    let mut facts = scene("Con target");
    facts.git = scene("En un repo").git;
    facts.folder = scene("En un repo").folder;
    facts.outside = Some("olmeca".to_owned());
    for look in [Layout::Crypt, Layout::Ribbon, Layout::Islands] {
        let row = plain(&facts, &layout(look, Reshape::default()), 80)[0].clone();
        assert!(
            row.contains("feat/impacket-creds") && row.contains("crates"),
            "{row}"
        );
        assert!(
            !row.contains("10.10.14.7") && row.contains("10.10.11.42"),
            "{row}"
        );
    }
}

#[test]
fn the_jobs_are_said_once() {
    let facts = Facts {
        jobs: 2,
        ..scene("Con target")
    };
    for (name, preset) in LAYOUT {
        let mut prompt = layout(*preset, Reshape::default());
        let dots = |prompt: &Prompt| plain(&facts, prompt, 120).concat().contains("••");
        assert!(dots(&prompt), "{name}");
        let Some(piece) = Piece::named("jobs") else {
            continue;
        };
        prompt.pieces.push(piece);
        assert!(!dots(&prompt), "{name}");
    }
}

/// All that is read with nothing written yet.
fn whole(facts: &Facts, prompt: &Prompt, columns: usize) -> String {
    let (drawn, _) = drawn(facts, prompt, columns);
    let canvas = Canvas {
        columns,
        ..Canvas::default()
    };
    let right = drawn.right_for(0, &canvas);
    let rows = drawn.above.iter().chain([&drawn.left]).chain(right);
    let rows = rows.chain(&drawn.below).map(|text| text.plain());
    rows.collect::<Vec<_>>().join("\n")
}

/// In every look, with every piece there is: a command that failed and a
/// tunnel that fell are there while anything that only informs is.
#[test]
fn what_is_wrong_is_the_last_to_go() {
    let informs: Vec<(Piece, String)> = samples()
        .into_iter()
        .map(|(piece, said)| (piece, said.text))
        // One as short as a number is in any address.
        .filter(|(piece, text)| kind(*piece).row.is_some() && text.len() > 2)
        .collect();
    let names: Vec<Piece> = informs.iter().map(|i| i.0).collect();
    let with = |more: &[Piece], rest: &[Piece]| Some([more, rest].concat());
    use Piece::{Dir, Git, Machine, Result, Target, Vpn};
    let sides = [
        (None, None),
        (
            with(&[Machine, Dir, Vpn, Git], &[]),
            with(&[Result, Target], &names),
        ),
        (with(&[Dir, Vpn, Git], &names), with(&[Result, Target], &[])),
        (with(&[Result, Vpn, Dir], &names), with(&[Target], &[])),
        (with(&[Dir], &[]), with(&[Vpn, Result, Target], &names)),
    ];
    let mut wrong = Vec::new();
    for (name, preset) in LAYOUT {
        for (at, (left, right)) in sides.iter().enumerate() {
            let mut prompt = layout(*preset, Reshape::default());
            prompt.lists.set(Side::Left, left.clone());
            prompt.lists.set(Side::Right, right.clone());
            if at == 0 {
                prompt.pieces.extend(&names);
            }
            for (failed, fallen) in [(true, false), (false, true), (true, true)] {
                let facts = Facts {
                    failed: failed.then_some(1),
                    tunnel: if fallen {
                        nosh_prompt::facts::Tunnel::Down("tun0".to_owned())
                    } else {
                        nosh_prompt::facts::Tunnel::Up("10.10.14.7".to_owned())
                    },
                    git: scene("En un repo").git,
                    said: samples(),
                    ..scene("Con target")
                };
                for columns in [
                    40, 44, 46, 48, 52, 56, 59, 60, 64, 70, 80, 90, 100, 120, 160,
                ] {
                    let text = whole(&facts, &prompt, columns);
                    let there =
                        (!failed || text.contains("× 1")) && (!fallen || text.contains("× tun0"));
                    let other = informs.iter().find(|i| text.contains(i.1.as_str()));
                    let must = columns >= 46;
                    if !there && (must || other.is_some()) {
                        let other = other.map(|i| i.0.name());
                        wrong.push(format!(
                            "{name} {at} {columns} {failed} {fallen} {other:?}: {text}"
                        ));
                    }
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{}:\n{}",
        wrong.len(),
        wrong[..wrong.len().min(25)].join("\n")
    );
}

/// A day of work, with pieces of every kind.
fn work() -> (Facts, Prompt) {
    use Piece::{Dir, Engagement, Git, Machine, Python, Result, Target, Vpn};
    let mut prompt = Prompt::default();
    let left = vec![Machine, Dir, Vpn, Git];
    prompt.lists.set(Side::Left, Some(left));
    let right = vec![Result, Python, Engagement, Target];
    prompt.lists.set(Side::Right, Some(right));
    let facts = Facts {
        git: scene("En un repo").git,
        said: samples(),
        ..scene("Falló")
    };
    (facts, prompt)
}

/// Who puts the address of the tunnel in a side wants to see it: the version
/// of a language goes before, and all shrink before any goes.
#[test]
fn the_tunnel_put_by_hand_outlives_a_language() {
    let (facts, mut prompt) = work();
    for (name, preset) in LAYOUT.iter().filter(|l| l.1.shape().rows != Rows::One) {
        prompt.layout = *preset;
        let at = |columns| whole(&facts, &prompt, columns);
        let mut last = (true, true, true);
        for columns in (60..=160).rev() {
            let text = at(columns);
            let there = |what: &str| text.contains(what);
            let now = (
                there("10.10.14.7"),
                there("3.13.1"),
                there("~/olmeca/scans"),
            );
            assert!(now.0 || !now.1, "{name} {columns}: {text}");
            // The folder is short by the time a language goes.
            assert!(now.1 || !now.2, "{name} {columns}: {text}");
            last = now;
        }
        assert!(!last.1, "{name}");
        // The one with words takes more.
        let roomy = at(if preset.shape().words { 140 } else { 120 });
        assert!(
            roomy.contains("10.10.14.7") && roomy.contains("3.13.1"),
            "{name}"
        );
    }
}

#[test]
fn no_two_segments_together_have_the_same_color() {
    let (facts, mut prompt) = work();
    for preset in [Layout::Ribbon, Layout::Mist] {
        prompt.layout = preset;
        for mode in [Mode::Dark, Mode::Light, Mode::Ansi] {
            let config = Config {
                prompt: prompt.clone(),
                ..Config::default()
            };
            let theme = Theme::new(&config, mode, Depth::True);
            let canvas = Canvas {
                columns: 160,
                ..Canvas::default()
            };
            let got = draw(&facts, &config, &theme, &canvas);
            let lines = got.above.iter().chain([&got.left]).chain(got.right.first());
            for line in lines {
                // Between two of the same color there is only an outline.
                let text = line.plain();
                assert!(
                    !text.contains(['\u{e0bb}', '│']),
                    "{preset:?} {mode:?}: {text}"
                );
            }
        }
    }
}

fn typed(text: &str) -> Typed {
    Typed::new(text).unwrap()
}

/// Whatever is typed goes between the pieces, in every look, and the line is
/// as wide as it says.
#[test]
fn a_typed_divider_is_in_every_look() {
    let mut facts = scene("En un repo");
    if let Some(git) = &mut facts.git {
        git.head = nosh_prompt::facts::Head::Branch("main".to_owned());
    }
    let mut seen = 0;
    for text in [">", "|", "λ", "::", "漢", "⚡", "e\u{301}", "~>"] {
        for fill in [Fill::None, Fill::Soft, Fill::Solid, Fill::Band] {
            for rows in [Rows::One, Rows::Above, Rows::Below] {
                let reshape = Reshape {
                    rows: Some(rows),
                    fill: Some(fill),
                    joint: Some(Joint::Typed(typed(text))),
                    icons: Some(Icons::None),
                    ..Reshape::default()
                };
                let mut prompt = layout(Layout::Classic, reshape);
                for columns in [24, 30, 40, 59, 60, 80, 120] {
                    prompt.pieces = vec![Piece::Dir, Piece::Git];
                    let (got, theme) = drawn(&facts, &prompt, columns);
                    let what = format!("{text} {fill:?} {rows:?} {columns}");
                    let lines = [&got.above, &got.below].into_iter().flatten();
                    for line in lines.chain([&got.left]) {
                        assert!(line.width() <= columns, "{what}: {}", line.plain());
                        let cells: usize = line
                            .plain()
                            .chars()
                            .map(|c| unicode_width::UnicodeWidthChar::width(c).unwrap_or(0))
                            .sum();
                        assert_eq!(line.width(), cells, "{what}");
                    }
                    let whole = plain(&facts, &prompt, columns).concat();
                    let both = whole.contains("main") && whole.contains("crates");
                    let there = whole.contains(&format!(" {text} "));
                    let over = whole.contains(&format!(" {text} main"));
                    assert_eq!(both, there && over, "{what}: {whole}");
                    seen += usize::from(both);
                    // One that counts bytes is told the width.
                    let zsh = got.left.zsh(&theme, false);
                    if rows == Rows::One && both && text == "漢" {
                        assert!(zsh.contains("%2{漢%}"), "{what}: {zsh}");
                    }
                }
            }
        }
    }
    assert!(seen > 500, "{seen}");
}

/// Between two backgrounds it ends the first one, read over its color.
#[test]
fn a_typed_divider_between_two_backgrounds() {
    let reshape = Reshape {
        fill: Some(Fill::Solid),
        joint: Some(Joint::Typed(typed(">"))),
        rows: Some(Rows::Above),
        icons: Some(Icons::None),
        ..Reshape::default()
    };
    let mut prompt = layout(Layout::Classic, reshape);
    prompt.mark = Mark::None;
    prompt.pieces = vec![Piece::Dir, Piece::Git];
    let facts = scene("En un repo");
    let (got, theme) = drawn(&facts, &prompt, 80);
    let zsh = got.above.unwrap().zsh(&theme, true);
    let (first, _) = zsh.split_once('>').unwrap();
    assert!(
        first.contains("crates") && first.contains("%K{#60a5fa}") && !first.contains("feat"),
        "{zsh}"
    );
    // Its own color, over the same background.
    prompt.joint_color = Some("#ff0000 bold".to_owned());
    let (got, theme) = drawn(&facts, &prompt, 80);
    let zsh = got.above.unwrap().zsh(&theme, true);
    assert!(zsh.contains("%F{#ff0000}%B>"), "{zsh}");
    prompt.reshape.fill = Some(Fill::None);
    let (got, theme) = drawn(&facts, &prompt, 80);
    let zsh = got.above.unwrap().zsh(&theme, true);
    assert!(zsh.contains("%F{#ff0000}%B > "), "{zsh}");
}

#[test]
fn a_typed_sign_says_who_and_how_it_went() {
    let sign = |prompt: &Prompt, facts: &Facts| {
        let (got, theme) = drawn(facts, prompt, 80);
        (got.left.zsh(&theme, true), got.past.zsh(&theme, true))
    };
    let mut prompt = layout(
        Layout::Classic,
        Reshape {
            sign: Some(Sign::Typed(typed("λ"))),
            ..Reshape::default()
        },
    );
    prompt.mark = Mark::None;
    prompt.pieces = Vec::new();
    let facts = Facts::default();
    let failed = Facts {
        failed: Some(1),
        ..Facts::default()
    };
    let root = Facts {
        root: true,
        ..Facts::default()
    };
    assert_eq!(sign(&prompt, &facts).0, "%F{#60a5fa}λ %f");
    assert_eq!(sign(&prompt, &failed).0, "%F{#f2b036}λ %f", "an error");
    assert_eq!(sign(&prompt, &root).0, "%F{#60a5fa}%B# %b%f");
    assert_eq!(sign(&prompt, &facts).1, "%F{#60a5fa}λ %f", "as it was");
    prompt.sign_root = Some(typed("λλ"));
    prompt.sign_color = Some("#ff8800".to_owned());
    assert_eq!(sign(&prompt, &root).0, "%F{#ff8800}%Bλλ %b%f");
    assert_eq!(sign(&prompt, &failed).0, "%F{#f2b036}λ %f");
    // One that zsh would take for something of its own.
    prompt.reshape.sign = Some(Sign::Typed(typed("$%")));
    assert_eq!(sign(&prompt, &facts).0, "%F{#ff8800}$%{%}%% %f");
    // As a typewriter writes it.
    prompt.charset = Charset::Ascii;
    for (text, ascii) in [("❯", "> "), ("»»", ">> "), ("λ", "> "), ("$", "$ ")] {
        prompt.reshape.sign = Some(Sign::Typed(typed(text)));
        assert_eq!(drawn(&facts, &prompt, 80).0.left.plain(), ascii);
    }
}

/// A role of the palette or any color, for the text, and for what is behind it
/// where there is something.
#[test]
fn a_piece_has_the_color_it_is_given() {
    let facts = scene("Con target");
    let zsh = |fill: Fill, piece: Piece, color: &str| {
        let reshape = Reshape {
            fill: Some(fill),
            rows: Some(Rows::Above),
            icons: Some(Icons::None),
            ..Reshape::default()
        };
        let mut prompt = layout(Layout::Classic, reshape);
        prompt.pieces = vec![piece];
        let own = prompt.own.entry(piece).or_default();
        own.set("color", Some(color));
        let (got, theme) = drawn(&facts, &prompt, 80);
        got.above.unwrap().zsh(&theme, true)
    };
    for (piece, text) in [
        (Piece::Dir, "~/olmeca/scans"),
        (Piece::Vpn, "10.10.14.7"),
        (Piece::Target, "10.10.11.42"),
    ] {
        for (color, seen) in [("#ff8800", "#ff8800"), ("mine", "#60a5fa")] {
            let none = zsh(Fill::None, piece, color);
            assert!(none.contains(&format!("%F{{{seen}}}")), "{none}");
            let soft = zsh(Fill::Soft, piece, color);
            assert!(soft.contains(&format!("%F{{{seen}}}")), "{soft}");
            let solid = zsh(Fill::Solid, piece, color);
            assert!(solid.contains(&format!("%K{{{seen}}}")), "{solid}");
            assert!(solid.contains(text), "{solid}");
        }
        // Both, said apart.
        for fill in [Fill::Soft, Fill::Solid] {
            let both = zsh(fill, piece, "bg=#112233 #ff8800");
            assert!(
                both.contains("%K{#112233}") && both.contains("%F{#ff8800}"),
                "{fill:?}: {both}"
            );
            let behind = zsh(fill, piece, "bg=#112233");
            assert!(behind.contains("%F{#fafafb}"), "{fill:?}: {behind}");
        }
    }
}

/// A branch is of its color also with changes, and these are seen as ever. One
/// that is all of it a warning is still one.
#[test]
fn what_asks_to_be_seen_keeps_its_color() {
    let zsh = |fill: Fill, piece: Piece, facts: &Facts| {
        let reshape = Reshape {
            fill: Some(fill),
            rows: Some(Rows::Above),
            ..Reshape::default()
        };
        let mut prompt = layout(Layout::Classic, reshape);
        prompt.pieces = vec![piece];
        let own = prompt.own.entry(piece).or_default();
        own.set("color", Some("#ff8800"));
        let (got, theme) = drawn(facts, &prompt, 80);
        got.above.unwrap().zsh(&theme, true)
    };
    let mut facts = scene("En un repo");
    let text = zsh(Fill::None, Piece::Git, &facts);
    let (name, changes) = text.split_once("creds").unwrap();
    assert!(name.contains("%F{#ff8800}"), "{text}");
    assert!(changes.contains("%F{#") && changes.contains("!1"), "{text}");
    let solid = zsh(Fill::Solid, Piece::Git, &facts);
    assert!(solid.contains("%K{#ff8800}"), "{solid}");
    let low = Said::new("9%").state(State::Attention);
    facts.said.insert(Piece::Battery, low);
    for fill in [Fill::None, Fill::Solid] {
        let text = zsh(fill, Piece::Battery, &facts);
        assert!(!text.contains("#ff8800"), "{text}");
    }
}

#[test]
fn one_knows_where_each_piece_is() {
    let facts = scene("Con target");
    for (reshape, rows) in [
        (Reshape::default(), 0),
        (Reshape::whole(Layout::Islands.shape()), 0),
        (
            Reshape {
                frame: Some(Frame::Rule),
                rows: Some(Rows::Above),
                ..Reshape::default()
            },
            1,
        ),
    ] {
        let mut prompt = layout(Layout::Classic, reshape);
        prompt.pieces = vec![Piece::Dir, Piece::Vpn, Piece::Target];
        let canvas = Canvas::default();
        let (got, _) = drawn(&facts, &prompt, canvas.columns);
        let places = got.places(2, &canvas);
        let names: Vec<Piece> = places.iter().map(|p| p.piece).collect();
        assert_eq!(names, prompt.pieces);
        assert!(places.iter().all(|p| p.row == rows), "{places:?}");
        let mut whole: Vec<String> = Vec::new();
        whole.extend(got.above.iter().flat_map(|t| t.lines().map(|l| l.plain())));
        if whole.is_empty() {
            let right = got.right_for(2, &canvas).unwrap();
            let blank = canvas.columns - got.at() - right.width();
            whole.push(got.left.plain() + &" ".repeat(blank) + &right.plain());
        }
        for (place, text) in places.iter().zip(["scans", "10.10.14.7", "10.10.11.42"]) {
            let cells = place.cells.len();
            let row = whole[place.row].chars().skip(place.cells.start).take(cells);
            let seen: String = row.collect();
            assert!(seen.trim_end().ends_with(text), "{seen}");
        }
    }
}
