//! Draws the window: nothing here decides anything.

use crate::app::{App, Shot};
use crate::canvas::{Anchor, Canvas, Rect};
use crate::fonts::{Cell, Voice};
use crate::icons::Icon;
use crate::layout::{AIR, CELL, EDGE, FRAME, Id, NAME, Target};
use crate::look::{Tones, indexed};
use crate::shadow;
use crate::terminal::{self, Grid};
use nosh_config::describe::{Part, Shown};
use nosh_config::section::Piece;
use nosh_config::section::shape::Charset;
use nosh_config::{Color, Rgb, Token};
use nosh_preview::menu::{self, in_ours, part_title};
use nosh_preview::{Preview, What, clip};
use nosh_prompt::text::width as cells;

pub const R_WINDOW: f32 = 24.0;
const R_CARD: f32 = 16.0;
const R_BOX: f32 = 13.0;
const BORDER: f32 = 2.0;
/// The letters of the terminal, twelve points, and those of the small ones.
const LETTER: f32 = 16.0;
const SMALL: f32 = 13.0;
/// The air of the terminal, and that of the small ones.
const PAD: f32 = 14.0;
const TEXT: f32 = 15.0;

/// What the window has around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    /// It is against the edges of the screen, or of other windows.
    Square,
    /// Its line and round corners.
    Round,
    /// And its shadow, already drawn around.
    Shadow,
}

pub fn draw(app: &mut App, canvas: &mut Canvas<'_>, frame: Frame) {
    let tones = app.tones;
    let whole = Rect::new(0.0, 0.0, app.size.0, app.size.1);
    canvas.fill(&whole, tones.bg);
    cards(app, canvas);

    // What moved goes under this.
    let view = app.layout.viewport;
    canvas.fill(&Rect::new(view.x, 0.0, view.w + EDGE, view.y), tones.bg);
    bar(app, canvas);

    header(app, canvas);
    rail(app, canvas);
    let place = app.layout.terminal;
    show(app, canvas, &place, Shot::Main, R_CARD, PAD);
    if let Some(id) = app.focus.filter(|_| app.focus_seen) {
        focus(app, canvas, id);
    }
    dragged(app, canvas);
    if frame != Frame::Square {
        edge(canvas, &whole, &tones, frame == Frame::Shadow);
    }
}

/// The border of the window. Out of its round corners there is nothing, or
/// its shadow.
fn edge(canvas: &mut Canvas<'_>, whole: &Rect, tones: &Tones, shadow: bool) {
    canvas.frame(whole, R_WINDOW, BORDER, tones.line);
    let (x, y, w, h) = canvas.snap(whole);
    let scale = canvas.scale;
    let size = (w as f32, h as f32);
    let radius = R_WINDOW * canvas.scale;
    let side = radius.ceil() as i32;
    let wide = canvas.map.width() as i32;
    let pixels = canvas.map.data_mut();
    for down in 0..side {
        for across in 0..side {
            let (dx, dy) = (radius - across as f32 - 0.5, radius - down as f32 - 0.5);
            let cover = (radius - dx.hypot(dy) + 0.5).clamp(0.0, 1.0);
            if cover >= 1.0 {
                continue;
            }
            for (px, py) in [
                (across, down),
                (w - 1 - across, down),
                (across, h - 1 - down),
                (w - 1 - across, h - 1 - down),
            ] {
                // A window smaller than its own corners has pixels in two.
                if px < 0 || py < 0 {
                    continue;
                }
                let at = (((y + py) * wide + x + px) * 4) as usize;
                let Some(pixel) = pixels.get_mut(at..at + 4) else {
                    continue;
                };
                for channel in pixel.iter_mut() {
                    *channel = (f32::from(*channel) * cover).round() as u8;
                }
                if shadow {
                    let (px, py) = (px as f32 + 0.5, py as f32 + 0.5);
                    let dark = shadow::at(px, py, size, radius, scale) * (1.0 - cover);
                    pixel[3] = pixel[3].saturating_add((dark * 255.0).round() as u8);
                }
            }
        }
    }
}

/// Bold text of the interface, with its middle at a height.
fn words(
    app: &mut App,
    canvas: &mut Canvas<'_>,
    text: &str,
    place: (f32, f32),
    anchor: Anchor,
    ink: Rgb,
) {
    canvas.text(&mut app.fonts, text, Voice::Bold, TEXT, place, anchor, ink);
}

fn width(app: &mut App, canvas: &Canvas<'_>, text: &str, size: f32) -> f32 {
    app.fonts.shape(Voice::Bold, size * canvas.scale, text).1 / canvas.scale
}

fn header(app: &mut App, canvas: &mut Canvas<'_>) {
    let tones = app.tones;
    let header = app.layout.header;
    let y = header.center().1;
    canvas.icon(
        Icon::Ghost,
        (header.x + 22.0, y),
        26.0,
        tones.accent,
        tones.bg,
    );
    let place = (header.x + 44.0, y);
    let (fonts, left) = (&mut app.fonts, Anchor::Left);
    canvas.text(fonts, "nosh", Voice::Bold, 22.0, place, left, tones.text);
    // The file cannot be read or written: which, and where.
    if let Some(trouble) = app.editor.trouble() {
        let name = app.editor.path().file_name();
        let name = name.map(|n| n.to_string_lossy()).unwrap_or_default();
        let text = match trouble.line {
            Some(line) => format!("{name}:{line}"),
            None => format!("{name}: {}", trouble.reason),
        };
        words(app, canvas, &text, (header.x + 108.0, y), left, tones.error);
    }
    for (id, icon, size) in [
        (Id::Undo, Icon::Undo, 22.0),
        (Id::Reset, Icon::Reset, 23.0),
        (Id::Close, Icon::Close, 20.0),
    ] {
        button(app, canvas, id, icon, size, tones.pane);
    }
}

/// A drawing that is pressed. One that would do nothing is only its line.
fn button(app: &App, canvas: &mut Canvas<'_>, id: Id, icon: Icon, size: f32, rest: Rgb) {
    let Some(rect) = app.layout.rect(id) else {
        return;
    };
    let tones = &app.tones;
    let (under, ink) = if !app.enabled(id) {
        canvas.frame(&rect, R_BOX, 1.5, tones.common);
        (rest, tones.text3)
    } else {
        let under = if app.hover() == Some(id) {
            tones.hover
        } else {
            rest
        };
        canvas.round(&rect, R_BOX, under);
        (under, tones.text)
    };
    canvas.icon(icon, rect.center(), size, ink, under);
}

fn part_icon(part: Part) -> Icon {
    match part {
        Part::Shape => Icon::Shape,
        Part::Pieces => Icon::Pieces,
        Part::Palette => Icon::Palette,
        Part::Past => Icon::Past,
        Part::Line => Icon::Line,
        Part::Tools => Icon::Tools,
        Part::Terminal => Icon::Screen,
    }
}

fn rail(app: &mut App, canvas: &mut Canvas<'_>) {
    let tones = app.tones;
    for target in app.layout.fixed.clone() {
        let Id::Part(part) = target.id else { continue };
        let (ink, under) = cell(app, canvas, &target, tones.bg);
        let (rect, y) = (target.rect, target.rect.center().1);
        canvas.icon(part_icon(part), (rect.x + 24.0, y), 20.0, ink, under);
        if app.layout.wide {
            let place = (rect.x + 44.0, y);
            words(app, canvas, part_title(part), place, Anchor::Left, ink);
        }
    }
}

/// The box of a cell among others. Gives the color of what goes in it, and its
/// own.
fn cell(app: &App, canvas: &mut Canvas<'_>, target: &Target, rest: Rgb) -> (Rgb, Rgb) {
    let tones = &app.tones;
    let (under, ink) = if app.chosen(target.id) {
        (tones.accent, tones.on_accent)
    } else if app.hover() == Some(target.id) {
        (tones.hover, tones.text)
    } else {
        (rest, tones.text)
    };
    canvas.round(&target.rect, R_BOX, under);
    (ink, under)
}

/// How far down the cards are, when they do not fit.
fn bar(app: &App, canvas: &mut Canvas<'_>) {
    let layout = &app.layout;
    if layout.reach <= 0.0 {
        return;
    }
    let view = layout.viewport;
    let room = view.h - EDGE;
    let long = (room * room / (room + layout.reach)).max(24.0);
    let y = view.y + (room - long) * layout.scroll / layout.reach;
    let x = view.right() + (EDGE - BORDER - 4.0) / 2.0;
    canvas.round(&Rect::new(x, y, 4.0, long), 2.0, app.tones.text3);
}

fn cards(app: &mut App, canvas: &mut Canvas<'_>) {
    let tones = app.tones;
    for card in &app.layout.cards {
        canvas.round(card, R_CARD, tones.pane);
    }
    for name in app.layout.names.clone() {
        let place = (name.x, name.y);
        words(app, canvas, name.text, place, Anchor::Left, tones.text);
    }
    let held = app.dragged().map(|d| d.0);
    let (top, bottom) = (app.layout.viewport.y, app.size.1);
    for (n, list) in app.layout.lists.clone().iter().enumerate() {
        // A side with nothing has a place all the same.
        if app.layout.in_list(n).next().is_none() {
            let slot = Rect::new(list.x + 12.0, list.y + 38.0, list.w - 24.0, CELL);
            canvas.frame(&slot, R_BOX, 1.5, tones.common);
        }
    }
    for target in app.layout.moving.clone() {
        let rect = target.rect;
        // Out of sight.
        if rect.bottom() < top || rect.y > bottom {
            continue;
        }
        match target.id {
            Id::Choice(ask, at) => answer(app, canvas, &target, ask, at),
            Id::More => more(app, canvas, &target),
            Id::Piece(piece) if held != Some(piece) => {
                if let Some(whole) = app.layout.piece(piece) {
                    piece_row(app, canvas, piece, &whole);
                }
            }
            Id::Add(piece) if held != Some(piece) => spare(app, canvas, piece, &rect),
            Id::Group(n) => {
                let (ink, _) = cell(app, canvas, &target, tones.common);
                if let Some((_, name)) = menu::groups().nth(n) {
                    words(app, canvas, name, rect.center(), Anchor::Middle, ink);
                }
            }
            Id::Search => {
                let text = app.search.clone();
                let empty = in_ours(["Buscar", "Search"]);
                field(app, canvas, &target, Some(Icon::Search), &text, empty);
            }
            Id::Field(n) => {
                let text = match (&app.draft, app.asks.get(n).map(|a| &a.takes)) {
                    (Some((at, text)), _) if *at == n => text.clone(),
                    (_, Some(What::Text(text))) => text.clone(),
                    _ => String::new(),
                };
                field(app, canvas, &target, None, &text, "");
            }
            Id::Side(n) => {
                let (ink, _) = cell(app, canvas, &target, tones.common);
                let name = nosh_config::describe::SIDES.get(n).map(|s| in_ours(s.1));
                let place = rect.center();
                words(app, canvas, name.unwrap_or(""), place, Anchor::Middle, ink);
            }
            Id::Back => button(app, canvas, target.id, Icon::Back, 18.0, tones.common),
            Id::Raise(_) => button(app, canvas, target.id, Icon::Up, 18.0, tones.common),
            Id::Lower(_) => button(app, canvas, target.id, Icon::Down, 18.0, tones.common),
            Id::Out(piece) if app.open == Some(piece) => {
                button(app, canvas, target.id, Icon::Close, 16.0, tones.common);
                open_piece(app, canvas, piece, &rect);
            }
            Id::Less(n) => {
                button(app, canvas, target.id, Icon::Back, 18.0, tones.common);
                if let Some((now, _)) = app.number(n) {
                    let place = (rect.right() + 6.0 + CELL / 2.0, rect.center().1);
                    let text = now.to_string();
                    words(app, canvas, &text, place, Anchor::Middle, tones.text);
                }
            }
            Id::Bigger(_) => button(app, canvas, target.id, Icon::Forward, 18.0, tones.common),
            _ => {}
        }
    }
}

fn more(app: &mut App, canvas: &mut Canvas<'_>, target: &Target) {
    let tones = app.tones;
    let (ink, under) = cell(app, canvas, target, tones.pane);
    let text = in_ours(if app.more {
        ["Menos", "Less"]
    } else {
        ["Más", "More"]
    });
    let (cx, cy) = target.rect.center();
    let wide = width(app, canvas, text, TEXT) + 24.0;
    let x = cx - wide / 2.0;
    words(app, canvas, text, (x, cy), Anchor::Left, ink);
    let icon = if app.more { Icon::Up } else { Icon::Down };
    canvas.icon(icon, (x + wide - 7.0, cy), 15.0, ink, under);
}

/// One of the answers of something to choose, drawn as what it does.
fn answer(app: &mut App, canvas: &mut Canvas<'_>, target: &Target, ask: usize, at: usize) {
    let tones = app.tones;
    let Some(what) = app.asks.get(ask) else {
        return;
    };
    let Some(title) = what.answers().get(at).map(|a| a.title.clone()) else {
        return;
    };
    let (shown, rect) = (what.shown, target.rect);
    match shown {
        Shown::Hue(token) => circle(app, canvas, target, ask, at, token),
        Shown::Name => {
            let (ink, _) = cell(app, canvas, target, tones.common);
            words(app, canvas, &title, rect.center(), Anchor::Middle, ink);
        }
        _ => {
            let (ink, _) = cell(app, canvas, target, tones.common);
            let place = (rect.x + 13.0, rect.y + NAME / 2.0 + 1.0);
            let (fonts, left) = (&mut app.fonts, Anchor::Left);
            canvas.text(fonts, &title, Voice::Bold, 14.0, place, left, ink);
            let inside = Rect::new(
                rect.x + FRAME,
                rect.y + NAME,
                rect.w - 2.0 * FRAME,
                rect.h - NAME - FRAME,
            );
            if shown == Shown::Swatch {
                swatch(app, canvas, &inside, ask, at);
            } else {
                show(app, canvas, &inside, Shot::Choice(ask, at), 9.0, AIR);
            }
        }
    }
}

fn plain(color: Color, tones: &Tones) -> Rgb {
    match color {
        Color::Rgb(rgb) => rgb,
        Color::Index(index) => indexed(index, tones),
        Color::Default => tones.text,
    }
}

/// The colors of a palette over its own background.
fn swatch(app: &mut App, canvas: &mut Canvas<'_>, place: &Rect, ask: usize, at: usize) {
    let preview = app.with_answer(&app.asks[ask], at);
    let tones = Tones::new(&preview.theme.palette, app.system_mode());
    canvas.round(place, 9.0, tones.terminal);
    let colors = preview.colors();
    let step = ((place.w - 28.0) / (colors.len() as f32 - 1.0)).min(24.0);
    let y = place.center().1;
    for (n, color) in colors.into_iter().enumerate() {
        let x = place.x + 14.0 + n as f32 * step;
        canvas.circle((x, y), 8.0, plain(color, &tones));
    }
}

/// A circle of a color. The chosen one has a ring around it, and says its name
/// under that of the setting; so does the one under the pointer.
fn circle(
    app: &mut App,
    canvas: &mut Canvas<'_>,
    target: &Target,
    ask: usize,
    at: usize,
    token: Token,
) {
    let tones = app.tones;
    let center = target.rect.center();
    let (chosen, hover) = (app.chosen(target.id), app.hover() == Some(target.id));
    // The name of the one under the pointer, or else of the chosen one, under
    // that of the setting.
    let row = |id: Option<Id>| matches!(id, Some(Id::Choice(n, _)) if n == ask);
    let said = if row(app.hover()) { hover } else { chosen };
    let first = app.layout.rect(Id::Choice(ask, 0));
    let left = app.layout.viewport.x;
    if let Some(first) = first.filter(|r| said && r.x > left + 100.0) {
        let title = app.asks[ask].answers()[at].title.clone();
        let place = (first.x - 100.0, first.center().1 + 10.0);
        let (fonts, left) = (&mut app.fonts, Anchor::Left);
        canvas.text(
            fonts,
            &title,
            Voice::Bold,
            13.0,
            place,
            left,
            tones.text2_on,
        );
    }
    if hover {
        canvas.round(&target.rect, R_BOX, tones.common);
    }
    if chosen {
        canvas.circle(center, 18.5, tones.text);
        canvas.circle(center, 16.0, if hover { tones.common } else { tones.pane });
    }
    let preview = app.with_answer(&app.asks[ask], at);
    let color = plain(preview.palette().color(token), &tones);
    canvas.circle(center, 13.0, color);
    let ink = Rgb::from(if tones.dark { 0x08_111f } else { 0xff_ffff });
    let value = app.asks[ask].answers()[at].value.clone();
    // The ones that follow something else say what.
    match value.as_deref() {
        Some("nosbar") => canvas.icon(Icon::Ghost, center, 15.0, ink, color),
        Some("wallpaper") => canvas.icon(Icon::Picture, center, 15.0, ink, color),
        Some("auto") => {
            let (fonts, middle) = (&mut app.fonts, Anchor::Middle);
            canvas.text(fonts, "A", Voice::Bold, 14.0, center, middle, ink);
        }
        _ => {}
    }
}

/// Somewhere to write.
fn field(
    app: &mut App,
    canvas: &mut Canvas<'_>,
    target: &Target,
    icon: Option<Icon>,
    text: &str,
    empty: &str,
) {
    let tones = app.tones;
    let rect = target.rect;
    let over = app.hover() == Some(target.id);
    let under = if over { tones.hover } else { tones.common };
    canvas.round(&rect, R_BOX, under);
    let y = rect.center().1;
    let mut x = rect.x + 14.0;
    if let Some(icon) = icon {
        canvas.icon(icon, (x + 8.0, y), 18.0, tones.text2, under);
        x += 26.0;
    }
    let writing = app.focus == Some(target.id)
        && (app.draft.is_some() || target.id == Id::Search && app.focus_seen);
    if text.is_empty() && !writing {
        words(app, canvas, empty, (x, y), Anchor::Left, tones.text2_on);
        return;
    }
    words(app, canvas, text, (x, y), Anchor::Left, tones.text);
    if writing {
        let end = x + width(app, canvas, text, TEXT) + 2.0;
        canvas.round(&Rect::new(end, y - 10.0, 2.0, 20.0), 1.0, tones.accent);
    }
}

// ------------------------------------------------------------------- pieces

/// The drawing of a piece: its own, or the one it has in the terminal.
fn piece_icon(
    app: &mut App,
    canvas: &mut Canvas<'_>,
    piece: Piece,
    (cx, cy): (f32, f32),
    ink: Rgb,
    under: Rgb,
) {
    let icon = match piece {
        Piece::Result => Icon::Result,
        Piece::Machine => Icon::Machine,
        Piece::Dir => Icon::Folder,
        Piece::Git => Icon::Git,
        Piece::Vpn => Icon::Vpn,
        Piece::Target => Icon::Target,
        _ => {
            let sign = nosh_prompt::piece::kind(piece).icon.of(Charset::Nerd);
            let side = canvas.px(18.0);
            let mask = sign
                .chars()
                .next()
                .and_then(|sign| app.fonts.picture(sign, side as f32 * 2.0, side, side));
            if let Some(mask) = mask {
                let x = canvas.px(cx) + canvas.origin.0 - side / 2;
                let y = canvas.px(cy) + canvas.origin.1 - side / 2;
                canvas.stamp(&mask, x + mask.left, y + mask.top, ink);
                return;
            }
            Icon::Piece
        }
    };
    canvas.icon(icon, (cx, cy), 19.0, ink, under);
}

/// What a piece says, as it is seen in the terminal, against the right. In
/// little room, its beginning.
fn sample(app: &mut App, canvas: &mut Canvas<'_>, piece: Piece, right: f32, y: f32, room: f32) {
    let cell = letters(app, canvas, SMALL);
    let air = canvas.px(7.0);
    let most = (canvas.px(room) - 2 * air) / cell.width;
    if most < 4 {
        return;
    }
    let shot = Shot::Piece(piece, most.min(60));
    if !app.pictures.contains_key(&shot) {
        let said = clip(&app.preview.piece(piece), most as usize);
        let columns = cells(&strip(&said)) as i32;
        let size = (columns * cell.width + 2 * air, cell.height + 2 * air);
        let picture = (columns > 0).then(|| {
            let grid = Grid::new(cell, size, 7.0, canvas.scale);
            let (preview, blocks) = (&app.preview, [vec![said]]);
            let (tones, text) = (app.tones, text_color(preview, &app.tones));
            let radius = 9.0 * canvas.scale;
            terminal::picture(
                &mut app.fonts,
                &blocks,
                &grid,
                size,
                radius,
                false,
                &tones,
                text,
            )
        });
        if let Some(picture) = picture.flatten() {
            app.pictures.insert(shot, picture);
        }
    }
    let Some(picture) = app.pictures.get(&shot) else {
        return;
    };
    let (wide, tall) = (picture.width() as i32, picture.height() as i32);
    let x = canvas.px(right) + canvas.origin.0 - wide;
    let y = canvas.px(y) + canvas.origin.1 - tall / 2;
    canvas.picture(picture, x, y);
}

/// Without the escape sequences.
fn strip(ansi: &str) -> String {
    let mut parts = ansi.split('\x1b');
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |all, part| {
        all + part.split_once('m').map_or("", |p| p.1)
    })
}

/// A piece in its list: it is taken by any part of it, pressing it opens what
/// it has to choose, and the button takes it out.
fn piece_row(app: &mut App, canvas: &mut Canvas<'_>, piece: Piece, whole: &Rect) {
    let tones = app.tones;
    let held = app.dragged().is_some();
    let over = |id| !held && app.hover() == Some(id);
    let (body, out) = (over(Id::Piece(piece)), over(Id::Out(piece)));
    let under = if body { tones.hover } else { tones.common };
    canvas.round(whole, R_BOX, under);
    let y = whole.center().1;
    let close = Rect::new(whole.right() - CELL, whole.y, CELL, CELL);
    let behind = if out { tones.hover } else { under };
    if out {
        canvas.round(&close, R_BOX, tones.hover);
    }
    let quiet = if out { tones.text } else { tones.text2 };
    canvas.icon(Icon::Close, close.center(), 14.0, quiet, behind);
    canvas.icon(Icon::Grip, (whole.x + 14.0, y), 16.0, tones.text2, under);
    piece_icon(app, canvas, piece, (whole.x + 38.0, y), tones.text, under);
    let name = nosh_preview::title(piece);
    let x = whole.x + 58.0;
    words(app, canvas, name, (x, y), Anchor::Left, tones.text);
    let right = close.x - 4.0;
    let ink = if body { tones.text } else { tones.text2 };
    canvas.icon(Icon::Sliders, (right - 10.0, y), 17.0, ink, under);
    let room = right - 26.0 - x - width(app, canvas, name, TEXT) - 8.0;
    sample(app, canvas, piece, right - 28.0, y, room);
}

/// A piece that is out: pressing it puts it in.
fn spare(app: &mut App, canvas: &mut Canvas<'_>, piece: Piece, rect: &Rect) {
    let tones = app.tones;
    let over = app.hover() == Some(Id::Add(piece));
    let under = if over { tones.hover } else { tones.common };
    canvas.round(rect, R_BOX, under);
    let y = rect.center().1;
    piece_icon(app, canvas, piece, (rect.x + 24.0, y), tones.text, under);
    let name = nosh_preview::title(piece);
    let x = rect.x + 44.0;
    words(app, canvas, name, (x, y), Anchor::Left, tones.text);
    let ink = if over { tones.text } else { tones.text2 };
    canvas.icon(Icon::Plus, (rect.right() - 20.0, y), 17.0, ink, under);
    let right = rect.right() - 38.0;
    let room = right - x - width(app, canvas, name, TEXT) - 8.0;
    sample(app, canvas, piece, right, y, room);
}

/// The name of the piece that is open, between its buttons.
fn open_piece(app: &mut App, canvas: &mut Canvas<'_>, piece: Piece, out: &Rect) {
    let tones = app.tones;
    let Some(back) = app.layout.rect(Id::Back) else {
        return;
    };
    let y = out.center().1;
    let x = back.right() + 26.0;
    piece_icon(app, canvas, piece, (x, y), tones.text, tones.pane);
    let name = nosh_preview::title(piece);
    let place = (x + 20.0, y);
    let (fonts, left) = (&mut app.fonts, Anchor::Left);
    canvas.text(fonts, name, Voice::Bold, 18.0, place, left, tones.text);
    let right = out.x - 2.0 * (CELL + 6.0) - 14.0;
    let room = right - place.0 - width(app, canvas, name, 18.0) - 10.0;
    sample(app, canvas, piece, right, y, room);
}

/// The piece on its way, over everything, and where it would go.
fn dragged(app: &mut App, canvas: &mut Canvas<'_>) {
    let Some((piece, rect)) = app.dragged() else {
        return;
    };
    let tones = app.tones;
    if let Some((x, y)) = app.pointer {
        if let Some((side, at)) = app.layout.slot(piece, x, y) {
            let list = app.layout.lists[side];
            let others: Vec<Rect> = app
                .layout
                .in_list(side)
                .filter(|(p, _)| *p != piece)
                .map(|(_, rect)| rect)
                .collect();
            let line = match (others.get(at), others.last()) {
                (Some(next), _) => next.y - 3.0,
                (None, Some(last)) => last.bottom() + 3.0,
                (None, None) => list.y + 38.0,
            };
            canvas.frame(&list, R_CARD, 2.0, tones.accent);
            let line = Rect::new(list.x + 12.0, line - 2.0, list.w - 24.0, 4.0);
            canvas.round(&line, 2.0, tones.accent);
        } else if app.over_spare(x, y)
            && let Some(card) = app.layout.cards.get(app.layout.lists.len())
        {
            canvas.frame(card, R_CARD, 2.0, tones.text2);
        }
    }
    if app.layout.piece(piece).is_some() {
        piece_row(app, canvas, piece, &rect);
    } else {
        spare(app, canvas, piece, &rect);
    }
    canvas.frame(&rect, R_BOX, 2.0, tones.accent);
}

/// The mark of the keyboard: inside, or outside of what already is of the
/// accent.
fn focus(app: &App, canvas: &mut Canvas<'_>, id: Id) {
    let Some(mut rect) = app.layout.rect(id) else {
        return;
    };
    let mut radius = R_BOX;
    if let Id::Piece(piece) = id
        && let Some(whole) = app.layout.piece(piece)
    {
        rect = whole;
    }
    let circle = matches!(id, Id::Choice(n, _) if matches!(app.asks[n].shown, Shown::Hue(_)));
    let moving = app.layout.moving.iter().any(|t| t.id == id);
    if moving && rect.y < app.layout.viewport.y - 5.0 {
        return;
    }
    if app.chosen(id) && !circle {
        // The line has to be seen apart.
        canvas.frame(&rect.inset(3.0), radius - 3.0, 2.0, app.tones.on_accent);
        (rect, radius) = (rect.inset(-3.0), radius + 3.0);
    }
    canvas.frame(&rect, radius, 2.5, app.tones.accent);
}

// ---------------------------------------------------------------- terminals

fn text_color(preview: &Preview, tones: &Tones) -> Rgb {
    match preview.theme.palette.color(Token::Text) {
        Color::Rgb(rgb) => rgb,
        _ => tones.text,
    }
}

fn letters(app: &App, canvas: &Canvas<'_>, size: f32) -> Cell {
    app.fonts.cell(size * canvas.scale, 0, 1)
}

fn show(app: &mut App, canvas: &mut Canvas<'_>, place: &Rect, shot: Shot, radius: f32, air: f32) {
    let (x, y, w, h) = canvas.snap(place);
    if w <= 0 || h <= 0 {
        return;
    }
    if !app.pictures.contains_key(&shot) {
        let size = if shot == Shot::Main { LETTER } else { SMALL };
        let grid = Grid::new(letters(app, canvas, size), (w, h), air, canvas.scale);
        let (preview, blocks) = blocks(app, shot, grid.columns);
        let apart = shot == Shot::Main && preview.config.prompt.spacing;
        // The colors of the terminal are those of what is seen in it.
        let tones = Tones::new(&preview.theme.palette, app.system_mode());
        let text = text_color(&preview, &tones);
        let radius = radius * canvas.scale;
        let fonts = &mut app.fonts;
        let picture = terminal::picture(fonts, &blocks, &grid, (w, h), radius, apart, &tones, text);
        if let Some(picture) = picture {
            app.pictures.insert(shot, picture);
        }
    }
    if let Some(picture) = app.pictures.get(&shot) {
        canvas.picture(picture, x, y);
    }
}

fn blocks(app: &App, shot: Shot, columns: usize) -> (Preview, Vec<Vec<String>>) {
    match shot {
        Shot::Choice(ask, at) => {
            let tall = app.tall(ask);
            let ask = &app.asks[ask];
            let preview = app.with_answer(ask, at).wide(columns);
            let rows = if ask.shown == Shown::Tool {
                app.preview.wide(columns).fitted(ask, at, tall)
            } else {
                preview.answer(ask, at)
            };
            (preview, vec![rows])
        }
        _ => {
            let preview = app.seen().wide(columns);
            let mut blocks = preview.part(app.part);
            // The one that is being looked at, or both.
            let about = app.about.and_then(|n| app.asks.get(n));
            if let Some(key) = about.map(|ask| ask.key.as_str()) {
                blocks = vec![preview.tool(key)];
            }
            if app.open.is_some() {
                blocks.insert(0, preview.everything());
            }
            (preview, blocks)
        }
    }
}
