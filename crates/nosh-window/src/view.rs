//! Draws the window: nothing here decides anything.

use crate::app::{App, Shot};
use crate::canvas::{Anchor, Canvas, Rect};
use crate::fonts::Voice;
use crate::icons::Icon;
use crate::layout::{CARD_GAP, EDGE, Id, Target};
use crate::look::Tones;
use crate::shadow;
use crate::terminal::{self, Grid};
use nosh_config::section::Piece;
use nosh_config::{Color, Rgb, Token};
use nosh_preview::{ACCENTS, Page, say};

pub const R_WINDOW: f32 = 24.0;
const R_CARD: f32 = 16.0;
const R_BOX: f32 = 13.0;
const R_CELL: f32 = 11.0;
const BORDER: f32 = 2.0;
/// The letters of the terminal: twelve points.
const LETTER: f32 = 16.0;
/// The columns the terminal has to have in the window as it opens.
const COLUMNS: f32 = 64.0;
/// Its air, and that of the small ones.
const AIR: f32 = 14.0;
const SMALL_AIR: f32 = 10.0;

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
    let top = Rect::new(view.x, 0.0, view.w, view.y);
    canvas.fill(&top, tones.bg);
    bar(app, canvas);

    header(app, canvas);
    let place = app.layout.terminal;
    big_terminal(app, canvas, &place);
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

fn header(app: &mut App, canvas: &mut Canvas<'_>) {
    let tones = app.tones;
    let header = app.layout.header;
    let y = header.center().1;
    let x = header.x + 10.0;
    canvas.text(
        &mut app.fonts,
        "Prompt",
        Voice::Bold,
        22.0,
        (x, y),
        Anchor::Left,
        tones.text,
    );
    // The file cannot be read or written: which, and where.
    if let Some(trouble) = app.editor.trouble() {
        let name = app.editor.path().file_name();
        let name = name.map(|n| n.to_string_lossy()).unwrap_or_default();
        let text = match trouble.line {
            Some(line) => format!("{name}:{line}"),
            None => format!("{name}: {}", trouble.reason),
        };
        let place = (x + 84.0, y);
        canvas.text(
            &mut app.fonts,
            &text,
            Voice::Bold,
            15.0,
            place,
            Anchor::Left,
            tones.error,
        );
    }
    let hover = app.hover();
    for target in app.layout.fixed.clone() {
        let rect = target.rect;
        match target.id {
            Id::Close | Id::Reset => {
                let on = app.enabled(target.id);
                let (icon, size) = if target.id == Id::Close {
                    (Icon::Close, 20.0)
                } else {
                    (Icon::Reset, 23.0)
                };
                let under = if !on {
                    canvas.frame(&rect, R_BOX, 1.5, tones.common);
                    tones.bg
                } else if hover == Some(target.id) {
                    canvas.round(&rect, R_BOX, tones.hover);
                    tones.hover
                } else {
                    canvas.round(&rect, R_BOX, tones.pane);
                    tones.pane
                };
                let ink = if on { tones.text } else { tones.text2 };
                canvas.icon(icon, rect.center(), size, ink, under);
            }
            Id::Tab(page) => {
                let text = say(match page {
                    Page::Shape => "Forma",
                    Page::Color => "Color",
                });
                let ink = cell(app, canvas, &target, tones.pane);
                let place = rect.center();
                canvas.text(
                    &mut app.fonts,
                    text,
                    Voice::Bold,
                    15.0,
                    place,
                    Anchor::Middle,
                    ink,
                );
            }
            _ => {}
        }
    }
}

/// The box of a cell among others. Gives the color of what goes in it.
fn cell(app: &App, canvas: &mut Canvas<'_>, target: &Target, rest: Rgb) -> Rgb {
    let tones = &app.tones;
    let (under, ink) = if app.chosen(target.id) {
        (tones.accent, tones.on_accent)
    } else if app.hover() == Some(target.id) {
        (tones.hover, tones.text)
    } else {
        (rest, tones.text)
    };
    canvas.round(&target.rect, R_CELL, under);
    ink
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
    let x = view.right() + (EDGE - BORDER - 3.0) / 2.0;
    let x = if layout.wide {
        view.right() + (CARD_GAP - 3.0) / 2.0
    } else {
        x
    };
    canvas.round(&Rect::new(x, y, 3.0, long), 1.5, app.tones.text3);
}

fn cards(app: &mut App, canvas: &mut Canvas<'_>) {
    let tones = app.tones;
    for card in &app.layout.cards {
        canvas.round(card, R_CARD, tones.pane);
    }
    for name in app.layout.names.clone() {
        let place = (name.x, name.y);
        let text = say(name.text);
        canvas.text(
            &mut app.fonts,
            text,
            Voice::Bold,
            15.0,
            place,
            Anchor::Left,
            tones.text,
        );
    }
    let held = app.dragged().map(|d| d.0);
    for target in app.layout.moving.clone() {
        let rect = target.rect;
        // Out of sight.
        if rect.bottom() < app.layout.viewport.y || rect.y > app.size.1 {
            continue;
        }
        match target.id {
            Id::Layout(n) => {
                boxed(app, canvas, &target);
                small_terminal(app, canvas, &rect, Shot::Layout(n));
            }
            Id::Commands(n) => {
                boxed(app, canvas, &target);
                small_terminal(app, canvas, &rect, Shot::Commands(n));
            }
            Id::Piece(piece) if held != Some(piece) => {
                if let Some(whole) = app.piece(piece) {
                    draw_piece(app, canvas, piece, &whole);
                }
            }
            Id::Past(n) => {
                let ink = cell(app, canvas, &target, tones.common);
                past(app, canvas, n, rect.center(), ink);
            }
            Id::Mark(n) => {
                let ink = cell(app, canvas, &target, tones.common);
                mark(app, canvas, n, rect.center(), ink);
            }
            Id::Theme(n) => {
                let ink = cell(app, canvas, &target, tones.common);
                let (icon, text) = [
                    (Icon::Screen, "Sistema"),
                    (Icon::Moon, "Oscuro"),
                    (Icon::Sun, "Claro"),
                ][n];
                let under = if app.chosen(target.id) {
                    tones.accent
                } else {
                    tones.common
                };
                named(app, canvas, icon, say(text), rect.center(), ink, under);
            }
            Id::Spacing => switch(app, canvas, &rect),
            Id::Accent(_) | Id::Mine(_) | Id::Error(_) => circle(app, canvas, &target),
            _ => {}
        }
    }
}

/// The box with a terminal inside: the chosen one is full of the accent.
fn boxed(app: &App, canvas: &mut Canvas<'_>, target: &Target) {
    let tones = &app.tones;
    let color = if app.chosen(target.id) {
        tones.accent
    } else if app.hover() == Some(target.id) {
        tones.hover
    } else {
        tones.common
    };
    canvas.round(&target.rect, R_BOX, color);
}

/// An icon and a word, in the middle.
fn named(
    app: &mut App,
    canvas: &mut Canvas<'_>,
    icon: Icon,
    text: &str,
    (cx, cy): (f32, f32),
    ink: Rgb,
    under: Rgb,
) {
    let wide = width(app, canvas, text);
    let x = cx - (wide + 26.0) / 2.0;
    canvas.icon(icon, (x + 9.0, cy), 20.0, ink, under);
    let place = (x + 26.0, cy);
    canvas.text(
        &mut app.fonts,
        text,
        Voice::Bold,
        15.0,
        place,
        Anchor::Left,
        ink,
    );
}

fn width(app: &mut App, canvas: &Canvas<'_>, text: &str) -> f32 {
    app.fonts.shape(Voice::Bold, 15.0 * canvas.scale, text).1 / canvas.scale
}

fn past(app: &mut App, canvas: &mut Canvas<'_>, n: usize, place: (f32, f32), ink: Rgb) {
    let (text, voice) = [
        ("❯", Voice::MonoBold),
        ("•", Voice::MonoBold),
        ("14:32", Voice::Bold),
        (say("Nada"), Voice::Bold),
    ][n];
    if voice == Voice::Bold {
        canvas.text(
            &mut app.fonts,
            text,
            voice,
            15.0,
            place,
            Anchor::Middle,
            ink,
        );
        return;
    }
    // One sign of the terminal: its own middle goes in the middle.
    let px = LETTER * canvas.scale;
    let cell = app.fonts.cell(px, 0, 1);
    let sign = text.chars().next().unwrap_or(' ');
    if let Some(mask) = app.fonts.letter(true, sign, &cell) {
        let x = canvas.px(place.0) + canvas.origin.0 - mask.width as i32 / 2;
        let y = canvas.px(place.1) + canvas.origin.1 - mask.height as i32 / 2;
        canvas.stamp(&mask, x, y, ink);
    }
}

fn mark(app: &mut App, canvas: &mut Canvas<'_>, n: usize, place: (f32, f32), ink: Rgb) {
    match n {
        0 => canvas.icon(Icon::Ghost, place, 22.0, ink, ink),
        1 => {
            let size = canvas.px(20.0);
            let logo = app.logo;
            match app.fonts.picture(logo, size as f32 * 2.0, size, size) {
                Some(mask) => {
                    let x = canvas.px(place.0) + canvas.origin.0 - size / 2;
                    let y = canvas.px(place.1) + canvas.origin.1 - size / 2;
                    canvas.stamp(&mask, x + mask.left, y + mask.top, ink);
                }
                // Without its font there is no logo to show.
                None => canvas.icon(Icon::Machine, place, 20.0, ink, ink),
            }
        }
        _ => canvas.text(
            &mut app.fonts,
            "–",
            Voice::Bold,
            15.0,
            place,
            Anchor::Middle,
            ink,
        ),
    }
}

/// The card is pressed whole; the switch is only a drawing.
fn switch(app: &mut App, canvas: &mut Canvas<'_>, rect: &Rect) {
    let tones = app.tones;
    if app.hover() == Some(Id::Spacing) {
        canvas.round(rect, R_CARD, tones.common);
        let place = (rect.x + 14.0, rect.center().1);
        let text = say("Aire");
        canvas.text(
            &mut app.fonts,
            text,
            Voice::Bold,
            15.0,
            place,
            Anchor::Left,
            tones.text,
        );
    }
    let on = app.chosen(Id::Spacing);
    let y = rect.center().1;
    let track = Rect::new(rect.right() - 13.0 - 45.0, y - 12.0, 45.0, 24.0);
    canvas.round(&track, 12.0, if on { tones.accent } else { tones.off });
    let x = if on {
        track.right() - 21.0
    } else {
        track.x + 3.0
    };
    let ball = Rect::new(x, y - 9.0, 18.0, 18.0);
    canvas.round(&ball, 9.0, if on { tones.on_accent } else { tones.text });
}

fn piece_name(piece: Piece) -> (Icon, &'static str) {
    match piece {
        Piece::Result => (Icon::Result, "Resultado"),
        Piece::Machine => (Icon::Machine, "Máquina"),
        Piece::Dir => (Icon::Folder, "Carpeta"),
        Piece::Git => (Icon::Git, "Git"),
        Piece::Vpn => (Icon::Vpn, "VPN"),
        Piece::Target => (Icon::Target, "Target"),
    }
}

/// `‹ eye icon name ›`
fn draw_piece(app: &mut App, canvas: &mut Canvas<'_>, piece: Piece, whole: &Rect) {
    let tones = app.tones;
    canvas.round(whole, R_BOX, tones.common);
    let hover = app.hover();
    let held = app.dragged().is_some();
    // Three things to press in one box: the one under the pointer lights up.
    let mut under = tones.common;
    for id in [
        Id::PieceBack(piece),
        Id::Piece(piece),
        Id::PieceForward(piece),
    ] {
        if held || hover != Some(id) {
            continue;
        }
        if let Some(rect) = app.layout.rect(id) {
            let radius = if matches!(id, Id::Piece(_)) {
                4.0
            } else {
                R_BOX
            };
            canvas.round(&rect, radius, tones.hover);
            if matches!(id, Id::Piece(_)) {
                under = tones.hover;
            }
        }
    }
    let y = whole.center().1;
    let faint = tones.text2.over(tones.common, 0.35);
    let arrows = [
        (Id::PieceBack(piece), Icon::Back, whole.x + 19.0),
        (Id::PieceForward(piece), Icon::Forward, whole.right() - 19.0),
    ];
    for (id, icon, x) in arrows {
        let ink = if app.enabled(id) { tones.text } else { faint };
        canvas.icon(icon, (x, y), 15.0, ink, tones.common);
    }
    let on = app.chosen(Id::Piece(piece));
    let ink = if on { tones.text } else { tones.text2 };
    let (icon, name) = piece_name(piece);
    let name = say(name);
    let wide = 51.0 + width(app, canvas, name);
    let x = whole.x + (whole.w - wide) / 2.0;
    let eye = if on { Icon::Eye } else { Icon::Hidden };
    canvas.icon(eye, (x + 9.0, y), 19.0, ink, under);
    canvas.icon(icon, (x + 35.0, y), 19.0, ink, under);
    let place = (x + 51.0, y);
    canvas.text(
        &mut app.fonts,
        name,
        Voice::Bold,
        15.0,
        place,
        Anchor::Left,
        ink,
    );
}

/// The piece on its way, over everything, and the place it would take.
fn dragged(app: &mut App, canvas: &mut Canvas<'_>) {
    let Some((piece, (dx, dy))) = app.dragged() else {
        return;
    };
    let tones = app.tones;
    let slot = app
        .pointer
        .and_then(|(x, y)| app.slot(x, y))
        .and_then(|n| app.piece(app.editor.order()[n]));
    if let Some(slot) = slot {
        canvas.frame(&slot, R_BOX, 2.0, tones.accent);
    }
    if let Some(whole) = app.piece(piece) {
        draw_piece(app, canvas, piece, &whole.moved(dx, dy));
    }
}

/// A circle of a color. The chosen one has a ring around it.
fn circle(app: &mut App, canvas: &mut Canvas<'_>, target: &Target) {
    let tones = app.tones;
    let center = target.rect.center();
    if app.chosen(target.id) {
        canvas.circle(center, 17.5, tones.text);
        canvas.circle(center, 15.0, tones.pane);
    } else if app.hover() == Some(target.id) {
        canvas.round(&target.rect, R_CELL, tones.common);
    }
    let color = app.sample(target.id);
    canvas.circle(center, 12.0, color);
    let ink = Rgb::from(if tones.dark { 0x08_111f } else { 0xff_ffff });
    match target.id {
        Id::Accent(0) => canvas.icon(Icon::Ghost, center, 14.0, ink, color),
        Id::Accent(n) if ACCENTS[n].0 == "wallpaper" => {
            canvas.icon(Icon::Picture, center, 14.0, ink, color);
        }
        Id::Mine(0) | Id::Error(0) => {
            canvas.text(
                &mut app.fonts,
                "A",
                Voice::Bold,
                14.0,
                center,
                Anchor::Middle,
                ink,
            );
        }
        _ => {}
    }
}

/// The mark of the keyboard: inside, or outside of what already is of the
/// accent.
fn focus(app: &App, canvas: &mut Canvas<'_>, id: Id) {
    let Some(mut rect) = app.layout.rect(id) else {
        return;
    };
    let mut radius = match id {
        Id::Layout(_) | Id::Commands(_) | Id::Reset | Id::Close => R_BOX,
        Id::Spacing => R_CARD,
        _ => R_CELL,
    };
    if let Id::Piece(piece) = id
        && let Some(whole) = app.piece(piece)
    {
        (rect, radius) = (whole, R_BOX);
    }
    let circle = matches!(id, Id::Accent(_) | Id::Mine(_) | Id::Error(_));
    let full = app.chosen(id) && !circle && !matches!(id, Id::Spacing | Id::Piece(_));
    if full {
        // Two of air: the line has to be seen apart.
        (rect, radius) = (rect.inset(-4.0), radius + 4.0);
    }
    let moving = app.layout.moving.iter().any(|t| t.id == id);
    if moving && rect.y < app.layout.viewport.y - 5.0 {
        return;
    }
    canvas.frame(&rect, radius, 2.0, app.tones.accent);
}

// ---------------------------------------------------------------- terminals

fn text_color(app: &App) -> Rgb {
    match app.preview.theme.palette.color(Token::Text) {
        Color::Rgb(rgb) => rgb,
        _ => app.tones.text,
    }
}

fn letters(app: &App, canvas: &Canvas<'_>) -> crate::fonts::Cell {
    // At a scale where the cells would grow, letters a little smaller: the
    // columns are what makes one prompt or another.
    let room = canvas.px(COLUMNS * LETTER * 0.6 + 1.0);
    app.fonts.cell(LETTER * canvas.scale, room, COLUMNS as i32)
}

fn show(app: &mut App, canvas: &mut Canvas<'_>, place: &Rect, shot: Shot, radius: f32, air: f32) {
    let (x, y, w, h) = canvas.snap(place);
    if w <= 0 || h <= 0 {
        return;
    }
    if !app.pictures.contains_key(&shot) {
        let grid = Grid::new(letters(app, canvas), (w, h), air, canvas.scale);
        let blocks = blocks(app, shot, grid.columns);
        let apart = shot == Shot::Main && app.config().prompt.spacing;
        let (tones, text) = (app.tones, text_color(app));
        let picture = terminal::picture(
            &mut app.fonts,
            &blocks,
            &grid,
            (w, h),
            radius * canvas.scale,
            apart,
            &tones,
            text,
        );
        if let Some(picture) = picture {
            app.pictures.insert(shot, picture);
        }
    }
    if let Some(picture) = app.pictures.get(&shot) {
        canvas.picture(picture, x, y);
    }
}

fn blocks(app: &App, shot: Shot, columns: usize) -> Vec<Vec<String>> {
    let preview = app.preview.wide(columns);
    match shot {
        Shot::Main if app.page == Page::Shape => preview.shape(!app.layout.wide),
        Shot::Main => preview.colors(!app.layout.wide),
        Shot::Layout(n) => {
            let layout = nosh_config::section::prompt::LAYOUT[n].1;
            vec![preview.layout(layout)]
        }
        Shot::Commands(n) => {
            let commands = nosh_config::section::line::COMMANDS[n].1;
            vec![vec![preview.commands(commands)]]
        }
    }
}

fn big_terminal(app: &mut App, canvas: &mut Canvas<'_>, place: &Rect) {
    show(app, canvas, place, Shot::Main, R_CARD, AIR);
}

fn small_terminal(app: &mut App, canvas: &mut Canvas<'_>, whole: &Rect, shot: Shot) {
    show(app, canvas, &whole.inset(6.0), shot, 9.0, SMALL_AIR);
}
