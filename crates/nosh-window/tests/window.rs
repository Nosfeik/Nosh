//! The window without a screen: what each thing writes, where a piece lands,
//! the keyboard, what moves, and what is drawn.

#![allow(clippy::unwrap_used, clippy::panic)]

use nosh_config::section::Piece;
use nosh_config::section::piece::PIECES;
use nosh_config::{File, Mode, Rgb, describe};
use nosh_preview::menu;
use nosh_window::app::{BASIC, To};
use nosh_window::layout::{Id, LEAST, LEAST_SIZE, Layer, Look, PLACES, Place, SIZE};
use nosh_window::look::Tones;
use nosh_window::stage::Key as Seg;
use nosh_window::{App, Frame, Key, Reply, still};
use std::collections::{BTreeMap, BTreeSet};

mod desk;
use desk::*;

// ------------------------------------------------------------------- turning on

#[test]
fn a_switch_puts_a_piece_in_the_prompt() {
    let Some(mut desk) = Desk::new(LEAST_PROMPT) else {
        return;
    };
    assert_eq!(desk.sides()[0], [Piece::Dir]);
    let there = |desk: &Desk, piece| desk.app.layout.rect(Id::Piece(piece)).is_some();
    assert!(!there(&desk, Piece::Vpn));
    desk.click(Id::Toggle(Piece::Vpn));
    assert!(there(&desk, Piece::Vpn), "it is seen at once");
    let text = "pieces = [\"dir\", \"vpn\"]\nleft = [\"dir\"]\nright = [\"vpn\"]\n";
    let lines = |text: &str| text.lines().map(str::to_owned).collect::<BTreeSet<_>>();
    assert_eq!(lines(&desk.file()), lines(text));
    // It has its place at once, though it is still on its way.
    desk.click(Id::Toggle(Piece::Target));
    assert_eq!(desk.sides()[1], [Piece::Vpn, Piece::Target]);
    desk.click(Id::Toggle(Piece::Vpn));
    assert!(!there(&desk, Piece::Vpn));
    assert_eq!(desk.sides()[1], [Piece::Target]);
    for _ in 0..3 {
        desk.click(Id::Undo);
    }
    assert_eq!(desk.file(), LEAST_PROMPT, "as it was");
    assert!(!desk.app.enabled(Id::Undo));
}

/// Whatever is on is in the prompt, and can be taken from there.
#[test]
fn every_piece_can_be_turned_on_and_is_seen() {
    let Some(mut desk) = Desk::new(LEAST_PROMPT) else {
        return;
    };
    let mut found = BTreeSet::new();
    let mut most = 0;
    let tiles = |desk: &Desk| -> Vec<Piece> {
        let all = desk.app.layout.targets.iter();
        let each = all.filter_map(|t| match t.id {
            Id::Toggle(piece) => Some(piece),
            _ => None,
        });
        each.collect()
    };
    for tab in 0..desk.app.tabs().len() {
        desk.app.look_in(tab);
        most = most.max(tiles(&desk).len());
        while let Some(piece) = tiles(&desk).into_iter().find(|p| !found.contains(p)) {
            found.insert(piece);
            if piece == Piece::Dir {
                continue;
            }
            desk.click(Id::Toggle(piece));
            // One that says what one writes asks for it.
            if desk.app.open == Some(piece) {
                desk.write("cliente");
                desk.key(Key::Enter);
                desk.app.enter(None);
            }
            assert!(
                desk.app.layout.rect(Id::Piece(piece)).is_some(),
                "{piece:?}"
            );
            // With what is written in the file the shell has something to say.
            let file = File::open(&desk.dir.join("nosh/config.toml")).unwrap();
            let prompt = &file.config().prompt;
            assert!(prompt.wanted().contains(&piece), "{piece:?}");
            assert!(!nosh_prompt::piece::lacks(prompt, piece), "{piece:?}");
            // A second text of one's own is there once there is a first one.
            if !matches!(piece, Piece::Text | Piece::Text2) {
                desk.app.key(UNDO, CTRL);
            }
        }
    }
    assert_eq!(found.len(), PIECES.len(), "all of them are somewhere");
    assert!(most <= 18, "{most} at once is a wall");
    assert!(BASIC.len() <= 8);
}

// ---------------------------------------------------------------- the piece in hand

#[test]
fn a_piece_lands_where_the_hand_opens() {
    let Some(mut desk) = Desk::new(FULL) else {
        return;
    };
    let piece = |piece| Id::Piece(piece);
    let start = desk.sides();
    let left = |desk: &mut Desk, piece| desk.app.layout.rect(Id::Piece(piece)).unwrap().x + 4.0;
    let (_, y) = desk.center(piece(Piece::Dir));
    let end = desk.app.layout.stage.right() - 10.0;
    use Piece::{Dir, Git, Machine, Result, Target, Vpn};
    for (what, x, side, want) in [
        // Before the first one, between two, after the last one.
        (Vpn, 30.0, 0, vec![Vpn, Machine, Dir, Git]),
        (Git, left(&mut desk, Vpn), 0, vec![Machine, Dir, Git, Vpn]),
        // To the other side, at its start and at its end.
        (Vpn, end, 1, vec![Result, Target, Vpn]),
        (
            Dir,
            left(&mut desk, Result) - 90.0,
            1,
            vec![Dir, Result, Target],
        ),
        (Target, 40.0, 0, vec![Target, Machine, Dir, Vpn, Git]),
    ] {
        desk.take(piece(what), (x, y));
        let to = desk.app.drag.as_ref().unwrap().to;
        assert!(
            matches!(to, Some(To::Slot(at, _)) if at == side),
            "{what:?}: {to:?}"
        );
        // The place it would have is seen, and nothing is written yet.
        assert!(desk.app.landing().is_some());
        assert_eq!(desk.file(), FULL);
        desk.app.release();
        desk.app.leave();
        assert_eq!(desk.sides()[side], want, "{what:?} to {x}");
        desk.click(Id::Undo);
        assert_eq!(desk.sides(), start);
    }
}

#[test]
fn a_piece_goes_out_or_back() {
    let Some(mut desk) = Desk::new(FULL) else {
        return;
    };
    let below = (300.0, desk.app.layout.stage.bottom() + 90.0);
    let on = |desk: &Desk| desk.app.config().prompt.wanted().contains(&Piece::Git);
    desk.take(Id::Piece(Piece::Git), below);
    assert_eq!(desk.app.drag.as_ref().unwrap().to, Some(To::Out));
    // Escape, or a pointer that leaves the window: it was only looked at.
    desk.key(Key::Escape);
    assert!(desk.app.drag.is_none());
    desk.app.release();
    desk.app.leave();
    desk.take(Id::Piece(Piece::Git), below);
    desk.app.leave();
    assert_eq!(desk.file(), FULL);
    desk.drag(Id::Piece(Piece::Git), below);
    assert!(!on(&desk));
    // From its box to the very place where one wants it.
    let (x, y) = desk.center(Id::Piece(Piece::Machine));
    desk.drag(Id::Toggle(Piece::Git), (x - 60.0, y));
    assert_eq!(desk.sides()[0][0], Piece::Git);
    // One that was never on, let go anywhere else, is still off.
    desk.drag(Id::Toggle(Piece::Time), below);
    assert!(!desk.app.config().prompt.wanted().contains(&Piece::Time));
}

#[test]
fn the_line_of_the_command_is_a_place_too() {
    let Some(mut desk) = Desk::new(&format!("{FULL}rows = \"above\"\n")) else {
        return;
    };
    let (_, above) = desk.center(Id::Piece(Piece::Dir));
    let command = desk.app.landing_rows();
    assert_eq!(command.len(), 2, "two rows to put things in");
    let below = command[1];
    assert!(below > above);
    let end = desk.app.layout.stage.right() - 30.0;
    for (x, y, side) in [
        (40.0, above, 0),
        (end, above, 1),
        (40.0, below, 2),
        (end, below, 3),
    ] {
        desk.take(Id::Piece(Piece::Dir), (x, y));
        let to = desk.app.drag.as_ref().unwrap().to;
        assert!(
            matches!(to, Some(To::Slot(at, _)) if at == side),
            "{x},{y}: {to:?}"
        );
        desk.app.leave();
    }
    desk.drag(Id::Piece(Piece::Target), (end, below));
    assert_eq!(desk.sides()[3], [Piece::Target]);
    assert!(desk.file().contains("beside = [\"target\"]"));
}

/// It is in the hand from where it was seen, though it had not arrived.
#[test]
fn a_piece_taken_on_its_way_does_not_jump() {
    let Some(mut desk) = Desk::new(LEAST_PROMPT) else {
        return;
    };
    desk.wait(0.5);
    desk.click(Id::Toggle(Piece::Vpn));
    desk.wait(0.05);
    let key = Seg::Piece(Piece::Vpn);
    let stage = desk.app.layout.stage;
    let at = |desk: &Desk| desk.app.stage.at(key, desk.app.motion.now).unwrap();
    let (x, y) = desk.center(Id::Piece(Piece::Vpn));
    let before = at(&desk);
    assert!(before.1 > stage.h * 0.6, "still on its way: {before:?}");
    desk.app.point(x, y);
    desk.app.press();
    desk.app.point(x + 32.0, y);
    let after = at(&desk);
    let near = (after.0 - before.0 - 32.0).hypot(after.1 - before.1);
    assert!(near < 1.0, "{before:?} {after:?}");
    // It comes to the hand, and is with it from there on.
    desk.wait(0.4);
    let (stage, hand) = (desk.app.layout.stage, desk.app.pointer().unwrap());
    let (x, y) = (at(&desk).0 + stage.x, at(&desk).1 + stage.y);
    assert!(
        (hand.0 - x) < 190.0 && (hand.1 - y).abs() < 72.0,
        "{hand:?} {x},{y}"
    );
    // And let go, it starts from the hand.
    desk.app.point(300.0, hand.1);
    let held = at(&desk);
    desk.app.release();
    assert_eq!(at(&desk), held);
    desk.wait(0.5);
    let goes = desk.app.stage.place(Piece::Vpn).unwrap();
    assert_eq!(at(&desk), (goes.0 as f32, goes.1 as f32));
}

// ------------------------------------------------------------------- choosing

/// All that could be changed before can be changed now, and how many things
/// there are at first is not all of them.
#[test]
fn every_setting_is_somewhere() {
    let mut found: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    // Some are only there when they change something.
    for text in [
        String::new(),
        FULL.to_owned(),
        format!("{FULL}fill = \"solid\"\n"),
        format!("{FULL}fill = \"solid\"\nrows = \"above\"\n"),
        format!("{FULL}rows = \"above\"\n"),
    ] {
        let Some(mut desk) = Desk::new(&text) else {
            return;
        };
        desk.places(|desk, _| {
            for control in &desk.app.controls {
                let mine = found.entry(control.ask.key.clone()).or_default();
                let values = control.ask.answers().iter();
                mine.extend(values.filter_map(|a| a.value.clone()));
            }
        });
        desk.app.show(Place::Prompt);
        for (_, piece) in PIECES {
            desk.app.enter(Some(*piece));
            let keys: BTreeSet<&str> = desk
                .app
                .controls
                .iter()
                .map(|c| c.ask.key.as_str())
                .collect();
            for ask in menu::piece_asks(desk.app.config(), *piece) {
                // In a piece that is always there, this one does nothing.
                let nothing = ask.key.ends_with(".show");
                assert!(nothing || keys.contains(ask.key.as_str()), "{}", ask.key);
            }
        }
    }
    // `sides` says where the pieces go by themselves, and here each one is
    // where it is put.
    for setting in describe::settings().filter(|s| s.key != "sides") {
        let values = found.get(setting.key);
        let values = values.unwrap_or_else(|| panic!("{} is nowhere", setting.key));
        for choice in setting.choices {
            // The looks with a name are what the other choices give; a few of
            // them are there to start from.
            let there = values.contains(choice.value)
                || setting.key == "layout"
                || (setting.key, choice.value) == ("sign", "arrow");
            assert!(there, "{} = {}", setting.key, choice.value);
        }
    }
}

/// What is under the pointer is tried in the terminal, and nothing is written.
#[test]
fn the_prompt_shows_what_is_pointed_at() {
    let Some(mut desk) = Desk::new(FULL) else {
        return;
    };
    let joint = |desk: &Desk| describe::get(&desk.app.seen().config, "joint").unwrap();
    let bar = desk.answer("joint", "bar");
    let (x, y) = desk.center(bar);
    desk.app.point(x, y);
    assert_eq!(joint(&desk), "space", "it may only be going by");
    assert!(desk.app.wake().is_some());
    desk.later(0.13);
    assert_eq!(joint(&desk), "bar");
    // In the same row, at once.
    let (other, _) = desk.center(desk.answer("joint", "slash"));
    desk.app.point(other, y);
    assert_eq!(joint(&desk), "slash");
    // And what is gone over on the way somewhere else is not tried.
    for id in [desk.answer("sign", "$"), desk.answer("rows", "above")] {
        let (x, y) = desk.center(id);
        desk.app.point(x, y);
        desk.later(0.03);
        assert_eq!(desk.app.seen().config, *desk.app.config());
    }
    desk.app.point(x, y);
    desk.later(0.13);
    // Between two of them it does not blink.
    let right = desk.app.layout.rect(bar).unwrap().right() + 3.0;
    desk.app.point(right, y);
    assert_eq!((desk.app.hover(), joint(&desk).as_str()), (None, "bar"));
    desk.app.leave();
    assert_eq!(joint(&desk), "space");
    assert_eq!(desk.file(), FULL);
    // The keyboard does the same.
    desk.app.focus = Some(bar);
    desk.app.focus_seen = true;
    desk.key(Key::Right);
    assert_eq!(joint(&desk), "slash");
    assert_eq!(desk.file(), FULL);
}

#[test]
fn a_field_takes_what_is_written() {
    let Some(mut desk) = Desk::new(FULL) else {
        return;
    };
    desk.click(Id::Piece(Piece::Vpn));
    let field = |desk: &Desk| desk.field("piece.vpn.icon");
    let id = field(&desk);
    desk.click(id);
    desk.write("@");
    let seen = desk.app.seen().config.prompt;
    let own = seen.of(Piece::Vpn).and_then(|own| own.get("icon"));
    assert_eq!(own, Some("@"), "it is seen as it is written");
    assert_eq!(desk.file(), FULL);
    desk.key(Key::Enter);
    assert!(desk.file().contains("[piece.vpn]\nicon = \"@\"\n"));
    assert!(desk.app.chosen(field(&desk)));
    // Escape leaves what there was, and an empty one forgets it.
    let id = field(&desk);
    desk.click(id);
    desk.write("x");
    desk.key(Key::Escape);
    assert!(desk.file().contains("icon = \"@\""));
    desk.click(id);
    desk.key(Key::Backspace);
    desk.key(Key::Enter);
    assert!(!desk.file().contains("icon"), "{}", desk.file());
}

#[test]
fn a_piece_has_its_own_things() {
    let Some(mut desk) = Desk::new(&FULL.replace("\"target\"]\n", "\"target\", \"time\"]\n"))
    else {
        return;
    };
    let start = desk.file();
    desk.click(Id::Piece(Piece::Time));
    assert_eq!(desk.app.open, Some(Piece::Time));
    let id = desk.switch("piece.time.seconds");
    desk.click(id);
    assert!(desk.file().contains("[piece.time]\nseconds = true\n"));
    assert_eq!(desk.app.open, Some(Piece::Time), "it is still open");
    desk.click(Id::Own(Piece::Time));
    assert_eq!(desk.file(), start);
    let color = desk.answer("piece.time.color", "error");
    desk.click(color);
    assert!(desk.file().contains("color = \"error\""));
    desk.click(Id::Undo);
    // Pressing where there is nothing only closes it.
    let (x, y) = (desk.app.layout.stage.right() - 40.0, SIZE.1 - 24.0);
    desk.app.point(x, y);
    desk.app.press();
    desk.app.release();
    desk.app.leave();
    assert_eq!(
        (desk.app.open, desk.file().as_str()),
        (None, start.as_str())
    );
    desk.click(Id::Piece(Piece::Time));
    desk.click(Id::Off(Piece::Time));
    assert_eq!(desk.app.open, None);
    assert!(!desk.app.config().prompt.wanted().contains(&Piece::Time));
}

/// The divider and the sign are any short text, and it is seen in the prompt as
/// it is written.
#[test]
fn a_divider_can_be_anything() {
    let Some(mut desk) = Desk::new(FULL) else {
        return;
    };
    let field = |desk: &Desk, key: &str| desk.field(key);
    let says = |desk: &Desk, text: &str| {
        let after = |seg: &nosh_window::stage::Seg| matches!(seg.key, Seg::After(..) | Seg::Sign);
        let segs = desk.app.stage.segs.iter().filter(|s| after(s));
        segs.filter(|s| s.cells.iter().map(|g| g.c).collect::<String>() == text)
            .count()
    };
    let id = field(&desk, "joint");
    desk.click(id);
    desk.write("::");
    assert_eq!(says(&desk, "::"), 4, "between each two");
    assert_eq!(desk.file(), FULL);
    desk.key(Key::Enter);
    assert!(desk.file().contains("joint = \"::\""));
    assert!(desk.app.chosen(field(&desk, "joint")));
    // What does not fit is not written: one sees what will be.
    desk.click(id);
    desk.write("::::");
    assert_eq!(desk.app.draft.as_ref().unwrap().1, ":::");
    desk.key(Key::Enter);
    assert!(desk.file().contains("joint = \":::\""));
    // From the clipboard, as much as fits, and only where one is writing.
    assert_eq!(desk.app.key(Key::Letter('v'), CTRL), Reply::Nothing);
    desk.click(id);
    for _ in 0..3 {
        desk.key(Key::Backspace);
    }
    assert_eq!(desk.app.key(Key::Letter('v'), CTRL), Reply::Paste);
    desk.app.paste("\u{e0b0}\nand more");
    desk.key(Key::Enter);
    assert!(desk.file().contains("joint = \"\u{e0b0}\""));
    let id = field(&desk, "sign");
    desk.click(id);
    desk.write("=>");
    desk.key(Key::Enter);
    assert!(desk.file().contains("sign = \"=>\""));
    assert_eq!(says(&desk, "=>"), 1);
    desk.click(desk.answer("joint", "bar"));
    assert!(desk.file().contains("joint = \"bar\""));
    assert!(!desk.app.chosen(field(&desk, "joint")));
}

/// Somebody's own settings open as they are, and the terminal has the same
/// prompt that the engine draws.
#[test]
fn what_one_had_is_what_one_sees() {
    let Some(mut desk) = Desk::new(FULL) else {
        return;
    };
    desk.wait(0.5);
    assert_eq!(desk.file(), FULL);
    assert!(!desk.app.enabled(Id::Undo));
    let preview = desk.app.seen().wide(200);
    let rows = preview.stage(nosh_preview::SAMPLE);
    let plain = |text: &str| {
        let cells = nosh_window::terminal::read(text);
        cells.iter().map(|g| g.c).collect::<String>()
    };
    let engine: String = plain(&rows[0].text).split_whitespace().collect();
    let mut segs: Vec<_> = desk.app.stage.segs.iter().collect();
    segs.sort_by_key(|s| s.x);
    let letters = segs.iter().flat_map(|s| s.cells.iter().map(|g| g.c));
    let window: String = letters.filter(|c| !c.is_whitespace()).collect();
    assert_eq!(window, engine);
    for piece in desk.app.config().prompt.wanted() {
        assert!(
            desk.app.layout.rect(Id::Piece(piece)).is_some(),
            "{piece:?}"
        );
    }
}

/// In a small window too: what is on is in sight, and can be taken.
#[test]
fn a_small_window_has_all_of_the_prompt() {
    let Some(mut desk) = Desk::new(FULL) else {
        return;
    };
    for size in [SIZE, (760.0, 560.0), LEAST_SIZE] {
        desk.app.resize(size, 1.25);
        for place in [Place::Prompt, Place::Colors, Place::Commands] {
            desk.app.show(place);
            for piece in desk.app.config().prompt.wanted() {
                let there = desk.app.layout.rect(Id::Piece(piece)).is_some();
                assert!(there, "{size:?} {place:?} {piece:?}");
            }
        }
    }
}

// ------------------------------------------------------------------- a hand

fn everything(mut look: impl FnMut(&Desk, &str)) {
    for size in [SIZE, (760.0, 560.0), LEAST_SIZE] {
        for text in [
            LEAST_PROMPT,
            FULL,
            "layout = \"ribbon\"\n",
            "left = [\"dir\", \"jobs\", \"nested\", \"vi\"]\nright = [\"jobs\"]\n",
        ] {
            let Some(mut desk) = Desk::new(text) else {
                return;
            };
            desk.app.resize(size, 1.25);
            for place in PLACES {
                desk.app.show(place);
                look(&desk, &format!("{size:?} {place:?} {text}"));
            }
            desk.places(|desk, what| look(desk, &format!("{size:?} {what} {text}")));
            desk.app.show(Place::Prompt);
            for tab in 0..desk.app.tabs().len() {
                desk.app.look_in(tab);
                look(&desk, &format!("{size:?} group {tab}"));
            }
            for piece in [Piece::Dir, Piece::Time, Piece::Kube, Piece::Text] {
                desk.app.enter(Some(piece));
                look(&desk, &format!("{size:?} {piece:?} {text}"));
                if desk.app.layout.rect(Id::Rest).is_some() {
                    desk.click(Id::Rest);
                    look(&desk, &format!("{size:?} {piece:?}, all of it, {text}"));
                }
            }
        }
    }
}

/// Nobody misses anything: all that can be pressed is as big as a finger, is in
/// the window, and is under nothing else.
#[test]
fn all_that_can_be_pressed_is_big() {
    everything(|desk, what| {
        let width = desk.app.size.0;
        let targets = &desk.app.layout.targets;
        for (n, one) in targets.iter().enumerate() {
            let rect = one.rect;
            assert!(rect.w >= LEAST && rect.h >= LEAST, "{what}: {one:?}");
            assert!(
                rect.x >= -0.1 && rect.right() <= width + 0.1,
                "{what}: {one:?}"
            );
            let head = |id: Id| matches!(id, Id::Own(_) | Id::Off(_));
            let below = desk.app.layout.pop_scroll > 0.0;
            for other in targets[..n].iter().filter(|o| o.layer == one.layer) {
                // What has gone up is under the name of the piece.
                if below && head(one.id) != head(other.id) {
                    continue;
                }
                // What takes a switch back is inside of it, and goes first.
                if let (Id::Switch(n), Id::Auto(m)) = (one.id, other.id)
                    && n == m
                {
                    continue;
                }
                // A hair is not a mistake: a pixel has a size.
                let small = rect.inset(0.2);
                assert!(!small.meets(&other.rect), "{what}: {one:?} {other:?}");
            }
            // The things one comes for are bigger.
            if matches!(one.id, Id::Toggle(_) | Id::Choice(..) | Id::Place(_)) {
                let tall = if matches!(one.id, Id::Choice(..)) {
                    44.0
                } else {
                    48.0
                };
                assert!(rect.h >= 48.0 && rect.w >= tall, "{what}: {one:?}");
            }
        }
    });
}

/// Every name fits before what it names.
#[test]
fn no_name_is_under_anything() {
    everything(|desk, what| {
        for (n, (x, y)) in &desk.app.layout.names {
            let control = &desk.app.controls[*n];
            let of = |id: Id| matches!(id, Id::Choice(m, _) | Id::Switch(m) | Id::Field(m) | Id::Less(m) if m == *n);
            let targets = &desk.app.layout.targets;
            let layer = targets.iter().find(|t| of(t.id)).unwrap().layer;
            let mine = |t: &&nosh_window::layout::Target| t.layer == layer;
            // What a letter takes, more or less.
            let end = x + control.title.chars().count() as f32 * 6.4;
            for target in targets.iter().filter(mine) {
                // The row of a switch is all of it.
                let over = control.look == Look::Wide && of(target.id);
                let there = target.rect.holds(*x + 1.0, *y) || target.rect.holds(end - 4.0, *y);
                assert!(over || !there, "{what}: {} {target:?}", control.title);
            }
        }
    });
}

#[test]
fn everything_can_be_done_with_the_keyboard() {
    let Some(mut desk) = Desk::new(FULL) else {
        return;
    };
    for (place, piece) in PLACES
        .map(|p| (p, None))
        .into_iter()
        .chain([(Place::Prompt, Some(Piece::Dir))])
    {
        desk.app.show(place);
        desk.app.enter(piece);
        desk.app.focus = None;
        let mut groups = Vec::new();
        for _ in 0..60 {
            desk.key(Key::Tab);
            let focus = desk.app.focus.unwrap();
            let group = desk.app.layout.target(focus).unwrap().group;
            if groups.contains(&group) {
                break;
            }
            groups.push(group);
        }
        let open = piece.is_some();
        let stops: Vec<_> = desk
            .app
            .layout
            .targets
            .iter()
            .filter(|t| (t.layer == Layer::Pop) == open && desk.app.enabled(t.id))
            .copied()
            .collect();
        for target in &stops {
            assert!(groups.contains(&target.group), "{:?}", target.id);
        }
        // And the arrows, through every one of a group.
        for target in stops.iter().filter(|t| t.layer != Layer::Stage) {
            let first = stops.iter().find(|t| t.group == target.group).unwrap();
            desk.app.focus = Some(first.id);
            desk.app.focus_seen = true;
            for _ in 0..20 {
                if desk.app.focus == Some(target.id) {
                    break;
                }
                desk.key(Key::Right);
            }
            assert_eq!(desk.app.focus, Some(target.id));
        }
    }
    assert_eq!(desk.file(), FULL, "to look is not to choose");
    // Back, the same way.
    desk.app.focus = None;
    desk.app.key(Key::Tab, SHIFT);
    assert!(desk.app.focus.is_some());
}

#[test]
fn a_piece_moves_with_the_arrows() {
    let Some(mut desk) = Desk::new(FULL) else {
        return;
    };
    use Piece::{Dir, Git, Machine, Result, Target, Vpn};
    // The places, and then the pieces of the prompt.
    for _ in 0..4 {
        desk.key(Key::Tab);
    }
    assert_eq!(desk.app.focus, Some(Id::Piece(Vpn)));
    desk.key(Key::Left);
    assert_eq!(desk.sides()[0], [Machine, Vpn, Dir, Git]);
    for _ in 0..3 {
        desk.key(Key::Right);
    }
    assert_eq!(desk.sides()[1], [Vpn, Result, Target], "to the other side");
    assert_eq!(desk.app.focus, Some(Id::Piece(Vpn)), "and it is still held");
    desk.key(Key::Left);
    assert_eq!(desk.sides()[0], [Machine, Dir, Git, Vpn]);
    // Enter opens it, and Escape goes back to it.
    desk.key(Key::Enter);
    assert_eq!(desk.app.open, Some(Vpn));
    assert_eq!(desk.key(Key::Escape), Reply::Nothing);
    assert_eq!(desk.app.focus, Some(Id::Piece(Vpn)));
    desk.key(Key::Delete);
    assert!(!desk.app.config().prompt.wanted().contains(&Vpn));
    assert_eq!(desk.app.focus, Some(Id::Piece(Git)));
    // Any letter looks for one, Enter goes to it and turns it on.
    desk.write("vpn");
    desk.key(Key::Enter);
    assert_eq!(desk.app.focus, Some(Id::Toggle(Vpn)));
    desk.key(Key::Enter);
    assert!(desk.app.config().prompt.wanted().contains(&Vpn));
    assert_eq!(desk.key(Key::Escape), Reply::Nothing, "the search first");
    assert_eq!(desk.key(Key::Escape), Reply::Nothing, "and the mark");
    assert_eq!(desk.key(Key::Escape), Reply::Close);
    while desk.app.enabled(Id::Undo) {
        desk.app.key(UNDO, CTRL);
    }
    assert_eq!(desk.file(), FULL, "as it was");
    desk.app.key(Key::Tab, CTRL);
    assert_eq!(desk.app.place, Place::Colors);
}

// ------------------------------------------------------------------- what moves

/// Nothing is asked of the machine while nothing moves.
#[test]
fn it_rests_when_nothing_moves() {
    let Some(mut desk) = Desk::new(LEAST_PROMPT) else {
        return;
    };
    desk.app.animate(false, None);
    assert!(desk.app.wake().is_some(), "a command is being typed");
    desk.wait(3.0);
    let rests = |app: &App| !app.dirty && !app.moving() && app.wake().is_none();
    assert!(rests(&desk.app));
    for id in [
        Id::Toggle(Piece::Vpn),
        Id::Place(Place::Colors),
        Id::Place(Place::Prompt),
        Id::Piece(Piece::Dir),
        Id::Off(Piece::Dir),
        Id::More,
    ] {
        desk.click(id);
        assert!(desk.app.dirty, "{id:?}");
        desk.wait(1.0 / 60.0);
        assert!(desk.app.moving(), "{id:?} moves");
        desk.wait(2.0);
        desk.app.tick(desk.now);
        assert!(rests(&desk.app), "{id:?}: it is over");
    }
}

/// Who asked for things not to move sees them where they go.
#[test]
fn without_motion_nothing_is_on_its_way() {
    let Some(mut desk) = Desk::new(LEAST_PROMPT) else {
        return;
    };
    desk.app.animate(true, None);
    assert_eq!(desk.app.typed(), nosh_preview::SAMPLE.len());
    desk.wait(0.02);
    for id in [Id::Toggle(Piece::Vpn), Id::Piece(Piece::Vpn), Id::Undo] {
        desk.click(id);
        still::still(&mut desk.app);
        assert!(!desk.app.moving(), "{id:?}");
    }
    let (sent, told) = std::sync::mpsc::channel();
    desk.app.animate(false, Some(told));
    sent.send(true).unwrap();
    desk.app.tick(9.0);
    assert!(desk.app.motion.still, "the desktop said it later");
}

// ------------------------------------------------------------------- the file

#[test]
fn a_file_changed_by_somebody_else_is_followed() {
    let Some(mut desk) = Desk::new("") else {
        return;
    };
    let path = desk.dir.join("nosh/config.toml");
    std::fs::write(&path, "rows = \"above\"\nmark = \"logo\"\n").unwrap();
    desk.app.reload();
    let above = desk.answer("rows", "above");
    assert!(desk.app.chosen(above) && desk.app.chosen(desk.answer("mark", "logo")));
    std::fs::write(&path, "rows = \n").unwrap();
    desk.app.reload();
    assert!(desk.app.editor.trouble().is_some());
    desk.click(desk.answer("rows", "below"));
    assert_eq!(desk.file(), "rows = \n", "what is broken is not touched");
    assert!(desk.app.chosen(above));
    still::still(&mut desk.app);
    // The bar has another accent.
    std::fs::write(&path, "").unwrap();
    std::fs::create_dir_all(desk.dir.join("nosbar")).unwrap();
    let bar = desk.dir.join("nosbar/settings.toml");
    std::fs::write(bar, "[notch]\naccent = \"teal\"\n").unwrap();
    desk.app.reload();
    desk.wait(0.5);
    assert_eq!(desk.app.tones().accent.to_string(), "#3fd0bd");
}

#[test]
fn a_place_goes_back_by_itself() {
    let Some(mut desk) = Desk::new("# Mine.\npast = \"dot\"\naccent = \"blue\"\n") else {
        return;
    };
    desk.app.show(Place::Commands);
    desk.click(Id::Reset);
    assert_eq!(desk.file(), "# Mine.\naccent = \"blue\"\n");
    assert!(!desk.app.enabled(Id::Reset));
    desk.app.show(Place::Colors);
    desk.click(Id::More);
    desk.click(Id::Reset);
    assert_eq!(desk.file(), "# Mine.\n");
    // What goes back is seen where it is.
    desk.app.show(Place::Tools);
    desk.app.key(UNDO, CTRL);
    assert_eq!(desk.app.place, Place::Colors);
}

// ------------------------------------------------------------------- pictures

/// Around the window there is its shadow, and none of its insides.
#[test]
fn it_never_draws_out_of_itself() {
    let Some(mut desk) = Desk::new(FULL) else {
        return;
    };
    for (width, height, scale) in [
        (480.0, 560.0, 1.0),
        (620.0, 600.0, 1.25),
        (950.0, 500.0, 1.6),
    ] {
        desk.app.resize((width, height), scale);
        for place in PLACES {
            desk.app.show(place);
            for down in 0..6 {
                desk.now += 0.05;
                desk.app.tick(desk.now);
                let real = |v: f32| (v * scale).round() as usize;
                let (w, h, air) = (real(width), real(height), 50);
                let (wide, tall) = (w + 2 * air, h + 2 * air);
                let mut pixels = vec![77u8; wide * tall * 4];
                let origin = (air as i32, air as i32);
                desk.app
                    .draw(&mut pixels, wide as u32, origin, Frame::Round);
                for (n, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
                    let (x, y) = (n % wide, n / wide);
                    let inside = (air..air + w).contains(&x) && (air..air + h).contains(&y);
                    assert!(
                        inside || *pixel == [77; 4],
                        "{x},{y} at {width}x{height}, {down}"
                    );
                }
                if down == 2 && place != Place::Tools {
                    desk.app.enter(Some(Piece::Dir));
                }
                desk.app.point(100.0, height - 100.0);
                desk.app.wheel(90.0);
            }
        }
    }
}

#[test]
fn any_size_and_scale_can_be_drawn() {
    let Some(mut desk) = Desk::new(FULL) else {
        return;
    };
    for size in [
        SIZE,
        LEAST_SIZE,
        (1.0, 1.0),
        (90.0, 60.0),
        (300.0, 2000.0),
        (901.0, 200.0),
    ] {
        for scale in [1.0, 1.25, 160.0 / 120.0, 1.6, 2.0] {
            desk.app.resize(size, scale);
            for place in PLACES {
                desk.app.show(place);
                desk.key(Key::Tab);
                let (width, height, pixels) = still::still(&mut desk.app);
                assert_eq!(pixels.len(), (width * height * 4) as usize);
            }
        }
    }
}

/// What is written is read, in every palette, dark and light.
#[test]
fn what_is_written_is_read() {
    let Some(desk) = Desk::new("") else { return };
    for palette in nosh_config::scheme::names() {
        for (theme, system) in [("dark", Mode::Dark), ("light", Mode::Light)] {
            let config = describe::set(desk.app.config(), "palette", palette).unwrap();
            let config = describe::set(&config, "theme", theme).unwrap();
            let preview = desk.app.seen().of(&config);
            let tones = Tones::new(&preview.theme.palette, system);
            let what = format!("{palette} {theme}");
            let reads = |ink: Rgb, on: Rgb, least: f64, which: &str| {
                let has = ink.contrast(on);
                assert!(has >= least, "{what}: {which} {has:.2}");
            };
            for (ground, name) in [
                (tones.bg, "window"),
                (tones.pane, "box"),
                (tones.common, "lit box"),
            ] {
                reads(tones.text, ground, 4.5, name);
                reads(tones.text2_on, ground, 4.5, name);
            }
            reads(tones.on_accent, tones.accent, 3.0, "switch");
            reads(tones.accent, tones.bg, 3.0, "mark");
            reads(tones.letter, tones.terminal, 4.5, "terminal");
        }
    }
}

#[test]
fn no_letter_is_small() {
    use nosh_window::app::{DRAWN, SAMPLE, TEXT};
    assert!([DRAWN, SAMPLE, TEXT].iter().all(|size| *size >= 13.0));
}
