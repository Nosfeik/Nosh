//! A click does what the hand meant: nothing goes from under the pointer, no
//! click is lost, and what is chosen is seen.

#![allow(clippy::unwrap_used, clippy::panic)]

mod desk;
use desk::*;

use nosh_config::section::Piece;
use nosh_config::section::piece::PIECES;
use nosh_config::{File, describe};
use nosh_window::layout::{Id, Layer, Look, Place, SIZE};
use nosh_window::stage::Key as SegKey;
use nosh_window::{Key, Reply};
use std::collections::BTreeMap;

const SMALL: (f32, f32) = (760.0, 560.0);

/// Every answer in sight: what it writes, and that to undo leaves the file as
/// it was.
#[test]
fn each_answer_writes_its_key() {
    let start = format!("# Mine.\nfuture = 1\n{FULL}");
    let Some(mut desk) = Desk::new(&start) else {
        return;
    };
    let mut seen = 0;
    desk.places(|desk, what| {
        for (n, control) in desk.app.controls.clone().into_iter().enumerate() {
            let answers = control.ask.answers();
            let ids: Vec<(Id, usize)> = match control.look {
                Look::Switch | Look::Cell | Look::Wide => vec![(Id::Switch(n), control.other())],
                _ => (0..answers.len())
                    .map(|at| (Id::Choice(n, at), at))
                    .collect(),
            };
            for (id, at) in ids {
                if !desk.app.enabled(id) {
                    continue;
                }
                let value = answers[at].value.clone().unwrap();
                let key = &control.ask.key;
                let what = format!("{what}: {key} = {value}");
                desk.click(id);
                if control.ask.now == Some(at) {
                    assert_eq!(desk.file(), start, "{what}: it was there");
                    continue;
                }
                let wrote = File::open(&desk.dir.join("nosh/config.toml")).unwrap();
                let wrote = describe::get(wrote.config(), key);
                assert_eq!(wrote.as_deref(), Some(value.as_str()), "{what}");
                desk.click(Id::Undo);
                assert_eq!(desk.file(), start, "{what} undone");
                seen += 1;
            }
        }
    });
    assert!(seen > 60, "{seen}");
}

/// Where each thing that can be pressed is.
fn spots(desk: &Desk) -> BTreeMap<String, [i32; 4]> {
    let all = desk.app.layout.targets.iter();
    all.filter(|t| t.layer != Layer::Stage)
        .map(|t| {
            let place = [t.rect.x, t.rect.y, t.rect.w, t.rect.h];
            (
                format!("{:?}", t.id),
                place.map(|v| (v * 4.0).round() as i32),
            )
        })
        .collect()
}

/// Presses all that chooses something in a layer. Before and after, everything
/// is where it was, and a second click in the same spot is of the same thing.
fn all_stays(desk: &mut Desk, layer: Layer, what: &str) -> usize {
    let mine = |desk: &Desk| -> Vec<Id> {
        let all = desk.app.layout.targets.iter().filter(|t| t.layer == layer);
        let chooses = |id: &Id| {
            matches!(
                id,
                Id::Choice(..)
                    | Id::Switch(_)
                    | Id::Auto(_)
                    | Id::Toggle(_)
                    | Id::Less(_)
                    | Id::Bigger(_)
            )
        };
        all.map(|t| t.id).filter(chooses).collect()
    };
    let mut seen = 0;
    for id in mine(desk) {
        if desk.app.layout.rect(id).is_none() || !desk.app.enabled(id) {
            continue;
        }
        let (x, y) = desk.center(id);
        let before = spots(desk);
        desk.app.point(x, y);
        assert_eq!(desk.app.hover(), Some(id), "{what}");
        desk.press();
        let after = spots(desk);
        for (name, place) in &before {
            // What takes something back is not there when there is nothing to.
            let comes_and_goes = name.starts_with("Auto");
            match after.get(name) {
                Some(there) => assert_eq!(there, place, "{what}: {id:?} moved {name}"),
                None => assert!(comes_and_goes, "{what}: {id:?} took {name} away"),
            }
        }
        let again = desk.app.hover();
        assert!(
            again.is_none() || again == Some(id),
            "{what}: where {id:?} was there is {again:?}"
        );
        desk.app.leave();
        seen += 1;
    }
    seen
}

#[test]
fn nothing_moves_because_of_a_click() {
    let mut seen = 0;
    for text in [
        LEAST_PROMPT,
        FULL,
        "rows = \"above\"\nfill = \"solid\"\n",
        "joint = \"round\"\n",
    ] {
        for size in [SIZE, SMALL] {
            let Some(mut desk) = Desk::new(text) else {
                return;
            };
            desk.app.resize(size, 1.25);
            desk.places(|desk, what| {
                let what = format!("{what} at {size:?} with {text}");
                seen += all_stays(desk, Layer::Content, &what);
            });
            for piece in [
                Piece::Dir,
                Piece::Time,
                Piece::Vpn,
                Piece::Took,
                Piece::Kube,
            ] {
                let own = "left = [\"dir\", \"time\", \"vpn\", \"took\", \"kube\"]\nright = []\n";
                let lists = |line: &&str| !line.starts_with("left") && !line.starts_with("right");
                let rest: Vec<&str> = text.lines().filter(lists).collect();
                let desk = &mut Desk::new(&format!("{own}{}\n", rest.join("\n"))).unwrap();
                desk.app.resize(size, 1.25);
                desk.app.enter(Some(piece));
                if desk.app.layout.rect(Id::Rest).is_some() {
                    desk.click(Id::Rest);
                }
                let what = format!("{piece:?} at {size:?} with {text}");
                seen += all_stays(desk, Layer::Pop, &what);
                assert_eq!(desk.app.open, Some(piece), "{what}: it is still open");
            }
        }
    }
    assert!(seen > 500, "{seen}");
}

/// Whatever is chosen of the look is seen above, also by who has one piece.
#[test]
fn a_choice_is_always_seen() {
    for text in [
        LEAST_PROMPT,
        "pieces = [\"dir\", \"vpn\"]\nleft = [\"dir\"]\nright = [\"vpn\"]\n",
        FULL,
    ] {
        let Some(mut desk) = Desk::new(text) else {
            return;
        };
        for key in ["joint", "sign", "fill", "mark", "rows"] {
            let mut all = desk.app.controls.iter();
            let at = all.position(|c| c.ask.key == key).unwrap();
            for n in 0..desk.app.controls[at].ask.answers().len() {
                let id = Id::Choice(at, n);
                if desk.app.chosen(id) {
                    continue;
                }
                // What there was, with the pointer in the same row.
                let now = desk.app.controls[at].ask.now.unwrap();
                let (x, y) = desk.center(Id::Choice(at, now));
                desk.app.point(x, y);
                desk.later(0.2);
                let before = desk.terminal();
                let (x, y) = desk.center(id);
                desk.app.point(x, y);
                desk.later(0.2);
                desk.press();
                assert_ne!(desk.terminal(), before, "{key} {n} with {text}");
                desk.app.leave();
                assert_ne!(desk.terminal(), before, "{key} {n}, just chosen");
                desk.click(Id::Undo);
                desk.later(3.0);
            }
        }
        // What is there for company is not of the prompt.
        let lines = |text: &str| {
            let mut all: Vec<String> = text.lines().map(str::to_owned).collect();
            all.sort();
            all
        };
        assert_eq!(lines(&desk.file()), lines(text));
        for (_, piece) in PIECES {
            let there = desk.app.layout.rect(Id::Piece(*piece)).is_some();
            assert_eq!(there, desk.wanted().contains(piece), "{piece:?}");
        }
    }
}

/// It comes while the divider is chosen, stays a moment, goes by itself, and
/// cannot be taken.
#[test]
fn a_piece_has_company_only_for_a_moment() {
    let Some(mut desk) = Desk::new(LEAST_PROMPT) else {
        return;
    };
    let company = |desk: &Desk| desk.app.stage.segs.iter().any(|s| s.guest);
    let (x, y) = desk.center(desk.answer("joint", "bar"));
    assert!(!company(&desk));
    // Going over it on the way somewhere else is nothing.
    desk.app.point(x, y);
    desk.later(0.05);
    assert!(!company(&desk));
    desk.later(0.2);
    assert!(company(&desk));
    assert!(desk.app.layout.rect(Id::Piece(Piece::Git)).is_none());
    desk.press();
    desk.later(3.0);
    assert!(company(&desk), "the pointer is still there");
    assert!(desk.app.wake().is_none(), "and nothing is left to do");
    desk.app.leave();
    desk.later(0.2);
    assert!(!company(&desk));
    // Also on the one that is chosen, and only after a moment.
    desk.app.point(x, y);
    desk.later(0.05);
    assert!(!company(&desk));
    desk.later(0.2);
    assert!(company(&desk));
    let (other, _) = desk.center(desk.answer("joint", "slash"));
    desk.app.point(other, y);
    desk.press();
    desk.app.leave();
    desk.later(0.5);
    assert!(company(&desk), "it was just chosen");
    desk.later(1.2);
    assert!(!company(&desk));
    assert_eq!(desk.wanted(), [Piece::Dir]);
    assert!(desk.app.wake().is_none());
}

/// What is seen because it is pointed at is still seen while it is pressed,
/// also if that closes the options of a piece.
#[test]
fn the_prompt_does_not_go_back_in_the_middle_of_a_click() {
    let Some(mut desk) = Desk::new(FULL) else {
        return;
    };
    desk.click(Id::Piece(Piece::Vpn));
    let solid = desk.answer("fill", "solid");
    let (x, y) = desk.center(solid);
    desk.app.point(x, y);
    desk.later(0.3);
    let surface = |desk: &Desk| describe::get(&desk.app.seen().config, "fill").unwrap();
    assert_eq!(surface(&desk), "solid");
    desk.app.press();
    assert_eq!((desk.app.open, surface(&desk).as_str()), (None, "solid"));
    desk.later(0.1);
    desk.app.release();
    assert_eq!(surface(&desk), "solid");
    assert_eq!(describe::get(desk.app.config(), "fill").unwrap(), "solid");
}

/// With the options of a piece open, a click on anything else does it: they
/// close, and nobody has to click twice.
#[test]
fn a_click_out_of_the_options_counts() {
    let Some(mut desk) = Desk::new(FULL) else {
        return;
    };
    let open = |desk: &mut Desk| {
        desk.click(Id::Piece(Piece::Vpn));
        assert_eq!(desk.app.open, Some(Piece::Vpn));
    };
    open(&mut desk);
    desk.click(Id::Toggle(Piece::Target));
    assert_eq!(desk.app.open, None);
    assert!(!desk.wanted().contains(&Piece::Target), "it did it");
    open(&mut desk);
    let id = desk.answer("sign", "λ");
    desk.click(id);
    assert_eq!(desk.app.open, None);
    assert!(desk.file().contains("sign = \"λ\""));
    // Another piece opens its own, and the same one closes them.
    open(&mut desk);
    desk.click(Id::Piece(Piece::Git));
    assert_eq!(desk.app.open, Some(Piece::Git));
    desk.click(Id::Piece(Piece::Git));
    assert_eq!(desk.app.open, None);
    // Where there is nothing, they only close.
    open(&mut desk);
    let file = desk.file();
    let stage = desk.app.layout.stage;
    desk.app.point(stage.right() - 6.0, stage.y + 8.0);
    desk.press();
    desk.app.leave();
    assert_eq!((desk.app.open, desk.file()), (None, file));
}

/// A hand that shakes clicks as any other.
#[test]
fn a_hand_that_shakes_still_clicks() {
    let Some(mut desk) = Desk::new(FULL) else {
        return;
    };
    let on = |desk: &Desk| desk.wanted().contains(&Piece::Time);
    // As far as a finger slides on a touchpad, slow or quick; and taken for a
    // moment and let go in its own box.
    for (dx, dy, slow) in [
        (7.0, 2.0, 0.3),
        (11.0, 3.0, 0.3),
        (24.0, 4.0, 0.05),
        (0.0, 7.0, 0.0),
        (40.0, 0.0, 0.3),
    ] {
        let before = on(&desk);
        let (x, y) = desk.center(Id::Toggle(Piece::Time));
        desk.app.point(x, y);
        desk.app.press();
        desk.later(slow);
        desk.app.point(x + dx, y + dy);
        desk.app.release();
        desk.app.leave();
        assert_ne!(on(&desk), before, "{dx},{dy} in {slow}");
    }
    // In the prompt, a piece opens its options.
    let file = desk.file();
    for far in [7.0, 14.0] {
        let (x, y) = desk.center(Id::Piece(Piece::Vpn));
        desk.app.point(x, y);
        desk.app.press();
        desk.later(0.3);
        desk.app.point(x + far, y + 2.0);
        desk.app.release();
        desk.app.leave();
        assert_eq!(desk.app.open, Some(Piece::Vpn), "{far}");
        assert_eq!(desk.file(), file);
        desk.app.enter(None);
    }
    // On the edge of a button, going out of it a little.
    let id = desk.answer("sign", ">");
    let rect = desk.app.layout.rect(id).unwrap();
    desk.app.point(rect.right() - 2.0, rect.y + 20.0);
    desk.app.press();
    desk.app.point(rect.right() + 5.0, rect.y + 20.0);
    desk.app.release();
    desk.app.leave();
    assert!(desk.file().contains("sign = \">\""));
}

/// Asking for more moves what was pressed, and pressing it twice is not to press
/// what comes in its place.
#[test]
fn a_double_click_is_not_of_what_comes() {
    let Some(mut desk) = Desk::new(FULL) else {
        return;
    };
    let file = desk.file();
    let (x, y) = desk.center(Id::More);
    desk.app.point(x, y);
    desk.press();
    assert!(desk.app.more);
    let view = desk.app.layout.view;
    let first = desk
        .app
        .layout
        .rect(desk.answer("layout", "classic"))
        .unwrap();
    assert!(view.holds(first.x, first.y), "what was asked for is seen");
    desk.later(0.15);
    desk.press();
    assert!(desk.app.more, "still open");
    assert_eq!(desk.file(), file);
    // Closed, it is all where it was.
    desk.later(0.5);
    desk.click(Id::More);
    assert_eq!(desk.app.layout.scroll, 0.0);
}

/// Escape goes from where one is to nowhere, and only from there out.
#[test]
fn escape_does_not_close_from_inside() {
    let Some(mut desk) = Desk::new(FULL) else {
        return;
    };
    desk.click(Id::Search);
    assert_eq!(desk.key(Key::Escape), Reply::Nothing, "an empty search");
    desk.click(Id::Search);
    desk.write("ssh");
    assert_eq!(desk.key(Key::Escape), Reply::Nothing);
    assert_eq!(desk.app.search, "", "first what was written");
    assert_eq!(desk.app.focus, Some(Id::Search));
    assert_eq!(desk.key(Key::Escape), Reply::Nothing, "then the field");
    assert_eq!(desk.app.focus, None);
    // The options of a piece, with a field open in them.
    desk.click(Id::Piece(Piece::Vpn));
    let id = desk.field("piece.vpn.icon");
    desk.click(id);
    assert_eq!(desk.key(Key::Escape), Reply::Nothing);
    assert_eq!(desk.app.open, Some(Piece::Vpn));
    assert_eq!(desk.key(Key::Escape), Reply::Nothing);
    assert_eq!(desk.app.open, None);
    assert_eq!(
        desk.key(Key::Escape),
        Reply::Nothing,
        "the mark of the keyboard"
    );
    assert_eq!(desk.key(Key::Escape), Reply::Close);
}

/// What a box says is found by it, and by what somebody would write.
#[test]
fn a_piece_is_found_by_what_it_says() {
    let Some(mut desk) = Desk::new(LEAST_PROMPT) else {
        return;
    };
    let mut find = |text: &str, piece: Piece| {
        desk.click(Id::Search);
        desk.write(text);
        let there = desk.app.layout.rect(Id::Toggle(piece)).is_some();
        assert!(there, "{text}: {piece:?}");
        // The cross takes it all back.
        desk.click(Id::Clear);
        let now = (desk.app.search.as_str(), desk.app.focus);
        assert_eq!(now, ("", Some(Id::Search)));
        assert!(desk.app.layout.rect(Id::Clear).is_none());
    };
    // The second text of one's own is not there without the first.
    let later = |piece: &Piece| matches!(piece, Piece::Text2 | Piece::Text3);
    for piece in PIECES.iter().map(|p| &p.1).filter(|p| !later(p)) {
        let name = nosh_preview::title(*piece).to_lowercase();
        for word in name.split(' ').filter(|w| w.len() > 2) {
            find(word, *piece);
        }
    }
    for (text, piece) in [
        ("contenedor", Piece::Machine),
        ("ssh", Piece::Machine),
        ("ip", Piece::Vpn),
        ("ip", Piece::Target),
        ("hora", Piece::Time),
        ("reloj", Piece::Time),
        ("bateria", Piece::Battery),
        ("docker", Piece::Docker),
        ("cpu", Piece::Load),
        ("internet", Piece::Wifi),
        ("tiempo", Piece::Took),
    ] {
        find(text, piece);
    }
}

/// To start again is to have what one had at the start: nothing that nobody has
/// turned on.
#[test]
fn starting_again_is_the_least() {
    for text in [LEAST_PROMPT, FULL] {
        let Some(mut desk) = Desk::new(text) else {
            return;
        };
        desk.click(Id::Toggle(Piece::Time));
        let before = desk.file();
        desk.click(Id::More);
        desk.click(Id::Reset);
        assert_eq!(desk.wanted(), [Piece::Dir]);
        assert!(!desk.app.enabled(Id::Reset));
        desk.click(Id::Undo);
        assert_eq!(desk.file(), before);
    }
}

/// A piece in the hand does not take any other out of sight, and goes first as
/// soon as its edge is before the first one.
#[test]
fn a_piece_in_the_hand_leaves_the_rest_in_sight() {
    for size in [SIZE, SMALL] {
        let Some(mut desk) = Desk::new(FULL) else {
            return;
        };
        desk.app.resize(size, 1.25);
        let first = desk.app.layout.rect(Id::Piece(Piece::Machine)).unwrap();
        let (_, y) = desk.center(Id::Piece(Piece::Target));
        for x in [size.0 / 2.0, 300.0, 200.0, 110.0] {
            desk.take(Id::Piece(Piece::Target), (x, y));
            for piece in desk.wanted() {
                let there = desk.app.stage.place(piece).is_some();
                assert!(there, "{size:?} {x}: {piece:?}");
            }
            desk.app.leave();
        }
        // Its own edge, and not its middle nor the pointer.
        let long = desk.app.layout.rect(Id::Piece(Piece::Target)).unwrap().w - 20.0;
        let x = first.center().0 - 8.0 + long / 2.0;
        desk.drag(Id::Piece(Piece::Target), (x, y));
        assert_eq!(desk.sides()[0][0], Piece::Target, "{size:?}");
    }
}

/// A switch of a program is on or off as the program has it, says so once it is
/// pressed, and can be taken back.
#[test]
fn a_switch_can_go_back_to_what_the_program_does() {
    let Some(mut desk) = Desk::new("") else {
        return;
    };
    desk.app.show(Place::Tools);
    desk.click(Id::Tab(1));
    let id = desk.switch("bat-grid");
    let Id::Switch(n) = id else { panic!() };
    assert!(desk.app.chosen(id) && desk.app.layout.rect(Id::Auto(n)).is_none());
    desk.click(id);
    assert_eq!(desk.file(), "bat-grid = false\n");
    assert!(!desk.app.chosen(id));
    desk.click(id);
    assert_eq!(desk.file(), "bat-grid = true\n");
    desk.click(Id::Auto(n));
    assert_eq!(desk.file(), "");
    assert!(desk.app.chosen(id));
}

/// A text of one's own is in the prompt when there is a text, and not before:
/// what the terminal shows is what the shell will.
#[test]
fn a_text_of_ones_own_is_on_when_it_says_something() {
    let Some(mut desk) = Desk::new(LEAST_PROMPT) else {
        return;
    };
    let shown = |desk: &Desk| {
        let mut segs: Vec<_> = desk.app.stage.segs.iter().collect();
        segs.sort_by_key(|s| s.x);
        let cells = segs.iter().flat_map(|s| s.cells.iter().map(|g| g.c));
        cells.collect::<String>()
    };
    let start = shown(&desk);
    let mut tabs = 0..desk.app.tabs().len();
    let there = |desk: &Desk| desk.app.layout.rect(Id::Toggle(Piece::Text)).is_some();
    tabs.find(|tab| {
        desk.app.look_in(*tab);
        there(&desk)
    });
    assert!(desk.app.sample(Piece::Text).is_empty());
    // It asks for the text at once, with nothing to press before writing.
    desk.click(Id::Toggle(Piece::Text));
    assert_eq!(desk.app.open, Some(Piece::Text));
    assert!(desk.app.draft.is_some());
    assert_eq!(
        (desk.file(), shown(&desk)),
        (LEAST_PROMPT.to_owned(), start)
    );
    assert!(!desk.app.on(Piece::Text));
    // Left without a word, nothing happened.
    desk.key(Key::Escape);
    desk.key(Key::Escape);
    assert_eq!(desk.app.open, None);
    assert_eq!(desk.file(), LEAST_PROMPT);
    // What is written is seen as it is written, and a click outside keeps it.
    desk.click(Id::Toggle(Piece::Text));
    desk.write("ACME");
    assert!(shown(&desk).contains("ACME"));
    assert_eq!(desk.file(), LEAST_PROMPT);
    let view = desk.app.layout.stage;
    desk.app.point(view.right() - 6.0, view.y + 6.0);
    desk.press();
    assert!(desk.app.on(Piece::Text) && desk.app.open.is_none());
    assert!(desk.file().contains("value = \"ACME\""), "{}", desk.file());
    assert!(shown(&desk).contains("ACME"));
    // One step back is all of it.
    desk.app.key(UNDO, CTRL);
    assert_eq!(desk.file(), LEAST_PROMPT);
    desk.click(Id::Toggle(Piece::Text));
    desk.write("x");
    desk.key(Key::Enter);
    // Without the text it is out again.
    let field = desk.field("piece.text.value");
    desk.click(field);
    desk.key(Key::Backspace);
    desk.key(Key::Enter);
    assert!(!desk.app.on(Piece::Text));
    assert_eq!(desk.wanted(), [Piece::Dir]);
    // And so it is when all of its own is taken back.
    let field = desk.field("piece.text.value");
    desk.click(field);
    desk.write("y");
    desk.key(Key::Enter);
    assert!(desk.app.on(Piece::Text));
    desk.click(Id::Own(Piece::Text));
    assert_eq!(desk.wanted(), [Piece::Dir]);
}

/// Nothing is drawn as a choice that does nothing: with one line and no
/// background, what is only for the others brings what it needs.
#[test]
fn every_choice_is_seen_in_the_terminal() {
    let Some(mut desk) = Desk::new(FULL) else {
        return;
    };
    desk.click(Id::More);
    let mut seen = 0;
    for key in ["frame", "ends", "gap", "fill", "rows"] {
        let mut all = desk.app.controls.iter();
        let ask = all.find(|c| c.ask.key == key).unwrap().ask.clone();
        for answer in ask.answers() {
            let value = answer.value.as_deref().unwrap();
            let id = desk.answer(key, value);
            assert!(desk.app.enabled(id));
            if desk.app.chosen(id) {
                continue;
            }
            let before = desk.terminal();
            desk.click(id);
            assert!(desk.app.chosen(id), "{key} = {value}");
            // No ends, or blanks, are what one line without them looks like.
            assert_ne!(desk.terminal(), before, "{key} = {value}");
            desk.click(Id::Undo);
            assert_eq!(desk.file(), FULL, "{key} = {value}: one step");
            seen += 1;
        }
    }
    assert!(seen > 14, "{seen}");
    // And each one is told from the others before it is chosen.
    for control in &desk.app.controls {
        for (n, face) in control.faces.iter().enumerate() {
            let same = control.faces[..n].contains(face);
            assert!(!same, "{}: {face:?} is twice", control.ask.key);
        }
    }
    // With the lines goes what was only for them.
    let both = desk.answer("frame", "both");
    desk.click(both);
    let one = desk.answer("rows", "one");
    desk.click(one);
    let frame = describe::get(desk.app.config(), "frame");
    assert_eq!(frame.as_deref(), Some("none"));
}

/// What is looked for stays between the drawing of its box and what forgets it.
#[test]
fn a_long_search_goes_over_nothing() {
    let Some(mut desk) = Desk::new(LEAST_PROMPT) else {
        return;
    };
    desk.write("x");
    desk.wait(0.6);
    let (field, clear) = (Id::Search, Id::Clear);
    let field = desk.app.layout.rect(field).unwrap();
    let clear = desk.app.layout.rect(clear).unwrap();
    let ends = |desk: &mut Desk| {
        let (wide, _, pixels) = nosh_window::still::still(&mut desk.app);
        let part = |x: f32, long: f32| -> Vec<u8> {
            let rows = field.y as usize + 6..field.bottom() as usize - 6;
            let row = |y: usize| {
                let at = (y * wide as usize + x as usize) * 4;
                pixels[at..at + long as usize * 4].to_vec()
            };
            rows.flat_map(row).collect()
        };
        (
            part(field.x + 6.0, 28.0),
            part(clear.x + 2.0, clear.w - 8.0),
        )
    };
    let short = ends(&mut desk);
    desk.write(&"wmwmwmwm ".repeat(9));
    desk.wait(0.6);
    assert!(short == ends(&mut desk));
}

/// From one line to two and back, the command is never over a piece.
#[test]
fn the_command_does_not_cross_the_pieces() {
    let Some(mut desk) = Desk::new(FULL) else {
        return;
    };
    let mut both = 0;
    for rows in ["above", "one", "below", "one", "above", "below"] {
        let id = desk.answer("rows", rows);
        desk.click(id);
        for _ in 0..60 {
            desk.now += 1.0 / 120.0;
            desk.app.tick(desk.now);
            let (now, stage) = (desk.now, &desk.app.stage);
            let cell = stage.cell.unwrap();
            let box_of = |key: SegKey| {
                let seg = stage.segs.iter().find(|s| s.key == key)?;
                let (x, y) = stage.at(key, now)?;
                let wide = (seg.cells.len() as i32 * cell.width) as f32;
                (stage.seen(key, now) > 0.02).then_some((x, y, wide))
            };
            let Some(command) = box_of(SegKey::Command) else {
                continue;
            };
            both += 1;
            for piece in desk.wanted() {
                let Some(piece) = box_of(SegKey::Piece(piece)) else {
                    continue;
                };
                // A line and the next one touch.
                let near = cell.height as f32 * 0.85;
                let over = (piece.1 - command.1).abs() < near
                    && piece.0 < command.0 + command.2 - 1.0
                    && command.0 < piece.0 + piece.2 - 1.0;
                assert!(!over, "{rows}: {command:?} is over {piece:?}");
            }
        }
    }
    assert!(both > 100, "{both}");
}
