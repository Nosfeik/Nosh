use super::*;
use nosh_config::File;
use std::path::PathBuf;

const ALL: Known = Known {
    background: true,
    font: true,
    ascii: false,
};

/// `None`: without a file.
fn start(name: &str, text: Option<&str>, known: Known) -> (Editor, Board) {
    let dir = std::env::temp_dir().join(format!("nosh-wizard-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    if let Some(text) = text {
        std::fs::write(&path, text).unwrap();
    }
    let editor = Editor::new(File::open(&path).unwrap());
    let store = Store::new(Some(path));
    let board = Board::new(
        &editor,
        &store,
        text.is_none(),
        known,
        Mode::Dark,
        Depth::True,
        Canvas::default(),
    );
    (editor, board)
}

fn end(editor: &Editor) -> String {
    let path = PathBuf::from(editor.path());
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    text
}

fn screen(board: &Board, columns: usize, rows: usize) -> String {
    strip(&board.draw(columns, rows).join("\n"))
}

/// The prompt over the rest.
fn prompt(board: &Board) -> String {
    screen(board, 80, 24)
        .lines()
        .nth(1)
        .unwrap_or_default()
        .to_owned()
}

/// Puts the bar at a row.
fn at(board: &mut Board, row: Row) {
    let to = board.rows().iter().position(|r| *r == row);
    board.at = to.unwrap_or_else(|| panic!("{row:?} is not there"));
}

fn press(board: &mut Board, keys: &[Key]) {
    for key in keys {
        assert_eq!(board.press(*key), Next::Stay, "{key:?}");
    }
}

/// What it is for: somebody who has never seen it turns
/// the VPN on, sees it, takes it to the left, and changes the divider.
#[test]
fn from_nothing_to_a_prompt() {
    let (mut editor, mut board) = start("new", None, ALL);
    assert_eq!(prompt(&board).trim(), "~/olmeca/scans ❯ ls");
    let text = screen(&board, 80, 24);
    assert!(text.contains("▌ [x] Carpeta"), "{text}");
    assert!(text.contains("  [ ] IP de la VPN"), "{text}");
    press(&mut board, &[Key::Down, Key::Down, Key::Space]);
    let text = screen(&board, 80, 24);
    assert!(text.contains("▌ [x] IP de la VPN"), "{text}");
    assert!(prompt(&board).ends_with("  vpn 10.10.14.7"), "{text}");
    press(&mut board, &[Key::Left]);
    assert_eq!(prompt(&board).trim(), "~/olmeca/scans vpn 10.10.14.7 ❯ ls");
    press(&mut board, &[Key::Left]);
    assert!(prompt(&board).trim().starts_with("vpn 10.10.14.7 ~/"));
    press(&mut board, &[Key::Left, Key::Right]);
    at(&mut board, Row::Look("joint"));
    press(&mut board, &[Key::Letter('|')]);
    assert_eq!(
        prompt(&board).trim(),
        "~/olmeca/scans | vpn 10.10.14.7 ❯ ls"
    );
    assert_eq!(board.press(Key::Enter), Next::Done);
    assert!(board.write(&mut editor));
    let want = "\
joint = \"|\"
sign = \"❯\"
icons = \"none\"
pieces = [\"dir\", \"vpn\"]
left = [\"dir\", \"vpn\"]
right = []
mark = \"none\"
";
    assert_eq!(end(&editor), want);
}

#[test]
fn what_is_on_is_in_the_prompt_as_its_row_says() {
    let (editor, mut board) = start("as-its-row", None, ALL);
    let rows = board.rows();
    let pieces = rows.iter().filter_map(|row| match row {
        Row::Piece(piece) => Some(*piece),
        _ => None,
    });
    for piece in pieces.collect::<Vec<_>>() {
        if !board.is_in(piece) {
            board.toggle(piece);
        }
        let preview = board.preview(&board.draft, 76);
        let says = strip(&preview.piece(piece));
        let says = says.trim();
        // Wherever the bar is.
        for row in [Row::Piece(Piece::Dir), Row::Piece(piece)] {
            at(&mut board, row);
            let prompt = prompt(&board);
            assert!(prompt.contains(says), "{piece:?} says {says:?}: {prompt}");
        }
        if piece != Piece::Dir {
            board.toggle(piece);
        }
    }
    end(&editor);
}

#[test]
fn it_starts_from_what_one_has() {
    let text = "# Mine.\nmark = \"logo\"\naccent = \"blue\"\nleft = [\"machine\", \"dir\", \"vpn\", \"git\"]\nright = [\"result\", \"target\"]\n";
    let (mut editor, mut board) = start("own", Some(text), ALL);
    let seen = screen(&board, 80, 24);
    for piece in [
        "Carpeta",
        "Rama de git",
        "IP de la VPN",
        "Target",
        "Máquina",
    ] {
        assert!(seen.contains(&format!("[x] {piece}")), "{seen}");
    }
    assert!(seen.contains("[ ] Hora"), "{seen}");
    // To save it as it is changes nothing.
    assert_eq!(board.press(Key::Enter), Next::Done);
    assert!(board.write(&mut editor));
    assert_eq!(std::fs::read_to_string(editor.path()).unwrap(), text);
    at(&mut board, Row::Piece(Piece::Git));
    press(&mut board, &[Key::Space]);
    at(&mut board, Row::Look("palette"));
    press(&mut board, &[Key::Right]);
    assert!(board.write(&mut editor));
    let text = end(&editor);
    assert!(
        text.contains("left = [\"machine\", \"dir\", \"vpn\"]"),
        "{text}"
    );
    assert!(text.contains("palette = \"azules\"") && text.contains("# Mine.\nmark = \"logo\""));
}

#[test]
fn a_piece_goes_along_the_line() {
    let (editor, mut board) = start("along", None, ALL);
    at(&mut board, Row::Piece(Piece::Target));
    press(&mut board, &[Key::Space]);
    at(&mut board, Row::Piece(Piece::Git));
    press(&mut board, &[Key::Space]);
    let sides = |board: &Board| menu::sides(&board.draft);
    assert_eq!(
        sides(&board)[..2],
        [vec![Piece::Dir, Piece::Git], vec![Piece::Target]]
    );
    press(&mut board, &[Key::Right]);
    assert_eq!(sides(&board)[1], [Piece::Git, Piece::Target]);
    press(&mut board, &[Key::Right, Key::Right]);
    assert_eq!(sides(&board)[1], [Piece::Target, Piece::Git]);
    // With a line for the command, on to it.
    at(&mut board, Row::Look("rows"));
    press(&mut board, &[Key::Right]);
    at(&mut board, Row::Piece(Piece::Git));
    press(&mut board, &[Key::Right, Key::Right]);
    assert_eq!(sides(&board)[3], [Piece::Git]);
    press(&mut board, &[Key::Left, Key::Left, Key::Left, Key::Left]);
    assert_eq!(sides(&board)[0], [Piece::Dir, Piece::Git]);
    // What waits for a command does not go before it.
    press(
        &mut board,
        &[Key::Letter('k'), Key::Letter('u'), Key::Letter('b')],
    );
    press(&mut board, &[Key::Space, Key::Escape]);
    at(&mut board, Row::Look("rows"));
    press(&mut board, &[Key::Left]);
    at(&mut board, Row::Piece(Piece::Kube));
    press(&mut board, &[Key::Left, Key::Left, Key::Left]);
    assert!(sides(&board)[1].contains(&Piece::Kube));
    end(&editor);
}

#[test]
fn any_text_is_typed() {
    let (editor, mut board) = start("typed", None, ALL);
    at(&mut board, Row::Look("sign"));
    press(&mut board, &[Key::Letter('=')]);
    press(&mut board, &[Key::Letter('漢'), Key::Letter('x')]);
    assert_eq!(describe::get(&board.draft, "sign").as_deref(), Some("=漢"));
    let text = screen(&board, 80, 24);
    assert!(text.contains("[=漢]"), "{text}");
    press(&mut board, &[Key::Delete]);
    assert_eq!(describe::get(&board.draft, "sign").as_deref(), Some("="));
    press(&mut board, &[Key::Delete]);
    assert!(prompt(&board).contains('❯'), "what there was");
    // Once one goes away, what is typed is another.
    press(
        &mut board,
        &[Key::Letter('a'), Key::Up, Key::Down, Key::Letter('b')],
    );
    assert_eq!(describe::get(&board.draft, "sign").as_deref(), Some("b"));
    end(&editor);
}

#[test]
fn the_rest_is_found() {
    let (editor, mut board) = start("found", None, ALL);
    at(&mut board, Row::More);
    press(&mut board, &[Key::Space]);
    let all = board.rows().len();
    // Three say what one writes, and there is where to write it in the window.
    assert_eq!(all, PIECES.len() - 3);
    assert!(!board.rows().contains(&Row::Piece(Piece::Text)));
    let text = screen(&board, 80, 24);
    assert!(text.contains("Pentest"), "{text}");
    for c in "bate".chars() {
        press(&mut board, &[Key::Letter(c)]);
    }
    assert_eq!(board.rows()[0], Row::Piece(Piece::Battery));
    press(&mut board, &[Key::Space, Key::Escape]);
    // It stays at hand, and one is at it.
    assert_eq!(board.rows()[board.at], Row::Piece(Piece::Battery));
    assert!(board.is_in(Piece::Battery));
    press(&mut board, &[Key::Space]);
    assert!(!board.is_in(Piece::Battery));
    assert_eq!(board.rows()[board.at], Row::Piece(Piece::Battery));
    // To write is to look for.
    press(&mut board, &[Key::Letter('q'), Key::Letter('q')]);
    assert!(board.rows().is_empty());
    press(&mut board, &[Key::Space, Key::Left, Key::Down, Key::Up]);
    press(&mut board, &[Key::Delete, Key::Delete, Key::Delete]);
    assert_eq!(board.view, View::Main);
    end(&editor);
}

#[test]
fn it_is_left_without_writing() {
    let (editor, mut board) = start("left", None, ALL);
    press(&mut board, &[Key::Down, Key::Space]);
    assert_eq!(board.press(Key::Escape), Next::Left);
    assert_eq!(board.press(Key::Quit), Next::Left);
    assert_eq!(end(&editor), "");
}

/// What the terminal says is not asked, and what it does not say is.
#[test]
fn only_what_is_not_known_is_asked() {
    let (editor, mut board) = start("fonts", None, Known::default());
    let text = screen(&board, 80, 24);
    assert!(
        text.contains("¿Cuál se ve bien?") && text.contains("4  ASCII"),
        "{text}"
    );
    press(&mut board, &[Key::Letter('3')]);
    assert_eq!(board.draft.prompt.charset, Charset::Unicode);
    let text = screen(&board, 80, 24);
    assert!(text.contains("[x] Carpeta"), "{text}");
    at(&mut board, Row::Look("theme"));
    end(&editor);
    let ascii = Known {
        ascii: true,
        ..Known::default()
    };
    let (mut editor, board) = start("ascii", Some(""), ascii);
    assert_eq!(board.view, View::Main);
    assert!(board.write(&mut editor));
    assert_eq!(end(&editor), "charset = \"ascii\"\n");
    // Somebody has said it already.
    let (editor, board) = start("said", Some("charset = \"unicode\"\n"), Known::default());
    assert_eq!(board.view, View::Main);
    end(&editor);
}

#[test]
fn the_aliases_go_together() {
    let (mut editor, mut board) = start("aliases", Some("alias-ls = true\n"), ALL);
    at(&mut board, Row::Aliases);
    assert!(screen(&board, 80, 30).contains("[-] Alias"));
    press(&mut board, &[Key::Space]);
    assert_eq!(board.aliases(), Some(true));
    assert!(board.write(&mut editor));
    press(&mut board, &[Key::Space]);
    assert_eq!(board.aliases(), Some(false));
    let want =
        "alias-ls = true\nalias-ll = true\nalias-la = true\nalias-lt = true\nalias-cat = true\n";
    assert_eq!(end(&editor), want);
}

/// Every value of every row can be reached and is marked as the one there is.
#[test]
fn each_value_is_marked() {
    let (editor, mut board) = start("values", None, ALL);
    for key in LOOK.iter().copied().filter(|k| *k != "theme") {
        at(&mut board, Row::Look(key));
        press(&mut board, &[Key::Left; 12]);
        let offers = board.offers(key);
        assert!(offers.len() > 1, "{key}");
        for (n, offer) in offers.iter().enumerate() {
            let now = board.now(key, &board.offers(key));
            assert_eq!(now, Some(n), "{key} = {}", offer.value);
            press(&mut board, &[Key::Right]);
        }
        press(&mut board, &[Key::Left; 12]);
    }
    end(&editor);
}

#[test]
fn it_fits_in_any_terminal() {
    let islands = "layout = \"islands\"\nmark = \"logo\"\n";
    for (name, text) in [
        ("least", None),
        ("empty", Some("")),
        ("islands", Some(islands)),
    ] {
        for known in [ALL, Known::default(), Known { ascii: true, ..ALL }] {
            let (editor, mut board) = start(&format!("fits-{name}"), text, known);
            for view in [board.view, View::Main, View::Search] {
                board.view = view;
                let few = if view == View::Search { 9 } else { 1 };
                for at in (0..board.count()).step_by(few) {
                    board.at = at;
                    for (columns, rows) in [(80, 24), (40, 12), (30, 8), (10, 3), (200, 60), (1, 1)]
                    {
                        let all = board.draw(columns, rows);
                        assert!(all.len() <= rows, "{view:?} {columns}x{rows}");
                    }
                    let text = screen(&board, 80, 24);
                    assert!(text.contains("esc"), "{text}");
                    let bar = text.contains('▌') || text.contains("| ");
                    assert!(bar, "one sees where one is: {text}");
                    for row in text.lines() {
                        assert!(width(row) <= 80, "{view:?}: {row}");
                    }
                }
            }
            end(&editor);
        }
    }
    // What a new one sees needs no scrolling, with two lines either.
    let (editor, mut board) = start("whole", None, ALL);
    at(&mut board, Row::Look("rows"));
    press(&mut board, &[Key::Right]);
    let text = screen(&board, 80, 24);
    assert!(
        text.contains("[x] Carpeta") && text.contains("Alias"),
        "{text}"
    );
    end(&editor);
}

/// Without a Nerd Font none of its drawings is seen, and with ASCII nothing
/// but its letters.
#[test]
fn only_what_the_font_has() {
    for (key, ascii) in [('3', false), ('4', true)] {
        let (editor, mut board) = start(&format!("font-{key}"), None, Known::default());
        press(&mut board, &[Key::Letter(key)]);
        for view in [View::Main, View::Search] {
            board.view = view;
            let text = screen(&board, 80, 100);
            let private = |c: char| matches!(c, '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..);
            assert!(!text.contains(private), "{text}");
            // But for what git and the pieces say of themselves.
            let signs = |c: char| "▌│─❯›●↑↓←→λ»•·".contains(c);
            assert!(!ascii || !text.contains(signs), "{text}");
        }
        end(&editor);
    }
}
