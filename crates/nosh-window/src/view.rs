//! Draws the window: nothing here decides anything.

use crate::anim::{MOVE, QUICK, Track};
use crate::app::{App, DRAWN, HOVER, SAMPLE, TEXT, To, letters_of, place_name};
use crate::canvas::{Anchor, Canvas, Rect, mix};
use crate::controls::{Control, Face, Sketch};
use crate::fonts::{Fonts, Voice};
use crate::icons::Icon;
use crate::layout::{EDGE, Id, Layer, Look, Place, ROW, Target};
use crate::look::Tones;
use crate::shadow;
use crate::stage::{self, Key as SegKey};
use crate::terminal::{BLANK, Glyph, read, write};
use nosh_config::Rgb;
use nosh_config::section::Piece;
use nosh_config::section::shape::Charset;
use nosh_preview::What;
use nosh_preview::menu::in_ours;
use nosh_preview::title as name_of;

pub const R_WINDOW: f32 = 24.0;
const R_CARD: f32 = 18.0;
const R_BOX: f32 = 13.0;
const BORDER: f32 = 2.0;

/// The first rows with a box that moves are the places and the groups; from
/// here on, what there is to choose.
pub const ROWS: usize = 10;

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

/// Where what a piece says starts in its box, and its middle.
pub fn sample_at(tile: &Rect) -> (f32, f32) {
    (tile.x + 50.0, tile.y + 43.0)
}

pub fn draw(app: &mut App, canvas: &mut Canvas<'_>, frame: Frame) {
    let tones = app.tones();
    let whole = Rect::new(0.0, 0.0, app.size.0, app.size.1);
    canvas.fill(&whole, tones.bg);
    let slide = app.slide();
    let arrives = app.motion.to(Track::Content, 1.0, MOVE);
    let view = app.layout.view;
    canvas.within(&view, |canvas| {
        canvas.faded(arrives, |canvas| {
            content(app, canvas, &tones, slide + (1.0 - arrives) * 16.0);
        });
    });
    bar(app, canvas, &tones);
    header(app, canvas, &tones);
    terminal(app, canvas, &tones);
    if app.layout.pop.is_some() {
        options(app, canvas, &tones);
    }
    if let Some(id) = app.focus.filter(|_| app.focus_seen) {
        focus(app, canvas, id, slide, &tones);
    }
    held(app, canvas, &tones);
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
    fonts: &mut Fonts,
    canvas: &mut Canvas<'_>,
    text: &str,
    place: (f32, f32),
    anchor: Anchor,
    ink: Rgb,
) {
    canvas.text(fonts, text, Voice::Bold, TEXT, place, anchor, ink);
}

/// How long a text of the interface is.
fn long(fonts: &mut Fonts, canvas: &Canvas<'_>, text: &str) -> f32 {
    fonts.shape(Voice::Bold, TEXT * canvas.scale, text).1 / canvas.scale
}

/// Letters of the terminal, with their middle at a height.
fn letters(
    fonts: &mut Fonts,
    canvas: &mut Canvas<'_>,
    cells: &[Glyph],
    size: f32,
    (x, y): (f32, f32),
    tones: &Tones,
) {
    let cell = fonts.cell(size * canvas.scale, 0, 1);
    let place = (
        canvas.px(x) + canvas.origin.0,
        canvas.px(y) + canvas.origin.1 - cell.height / 2,
    );
    write(canvas, fonts, cells, cell, place, tones);
}

/// 0 to 1: how much something is under the pointer.
fn over(app: &mut App, id: Id) -> f32 {
    let on = app.hover() == Some(id) && app.drag.is_none();
    app.motion.to(Track::Over(id), f32::from(on), HOVER)
}

/// And how much it is on.
fn on(app: &mut App, id: Id) -> f32 {
    let on = app.chosen(id);
    app.motion.to(Track::On(id), f32::from(on), MOVE)
}

fn header(app: &mut App, canvas: &mut Canvas<'_>, tones: &Tones) {
    let header = app.layout.header;
    canvas.fill(&header, tones.bg);
    let y = header.center().1;
    canvas.icon(Icon::Ghost, (EDGE + 18.0, y), 26.0, tones.accent);
    if header.w >= 560.0 {
        let place = (EDGE + 40.0, y);
        let fonts = &mut app.fonts;
        canvas.text(
            fonts,
            "nosh",
            Voice::Bold,
            21.0,
            place,
            Anchor::Left,
            tones.text,
        );
    }
    pill(
        app,
        canvas,
        |id| matches!(id, Id::Place(_)),
        0,
        tones.common,
    );
    let mut end = 0.0f32;
    for target in fixed(app) {
        let rect = target.rect;
        match target.id {
            Id::Place(place) => {
                let ink = mix(
                    tones.text2_on,
                    tones.text,
                    on(app, target.id).max(over(app, target.id)),
                );
                let icon = place_icon(place);
                let x = if app.layout.wide {
                    let name = place_name(place);
                    let at = (rect.x + 40.0, y);
                    words(&mut app.fonts, canvas, name, at, Anchor::Left, ink);
                    rect.x + 23.0
                } else {
                    rect.center().0
                };
                canvas.icon(icon, (x, y), 19.0, ink);
                end = end.max(rect.right());
            }
            Id::Undo => button(app, canvas, &target, Icon::Undo, 21.0, tones),
            Id::Close => button(app, canvas, &target, Icon::Close, 18.0, tones),
            _ => {}
        }
    }
    // The file cannot be read or written: which, and where.
    if let Some(trouble) = app.editor.trouble() {
        let name = app.editor.path().file_name();
        let name = name.map(|n| n.to_string_lossy()).unwrap_or_default();
        let text = match trouble.line {
            Some(line) => format!("{name}:{line}"),
            None => format!("{name}: {}", trouble.reason),
        };
        let place = (end + 16.0, y);
        words(
            &mut app.fonts,
            canvas,
            &text,
            place,
            Anchor::Left,
            tones.error,
        );
    }
}

fn fixed(app: &App) -> Vec<Target> {
    layer(app, Layer::Fixed)
}

fn layer(app: &App, layer: Layer) -> Vec<Target> {
    let all = app.layout.targets.iter();
    all.filter(|t| t.layer == layer).copied().collect()
}

fn place_icon(place: Place) -> Icon {
    match place {
        Place::Prompt => Icon::Shape,
        Place::Colors => Icon::Palette,
        Place::Commands => Icon::Line,
        Place::Tools => Icon::Tools,
    }
}

/// A drawing that is pressed. One that would do nothing is fainter.
fn button(
    app: &mut App,
    canvas: &mut Canvas<'_>,
    target: &Target,
    icon: Icon,
    size: f32,
    tones: &Tones,
) {
    let alive = f32::from(app.enabled(target.id));
    let alive = app.motion.to(Track::On(target.id), alive, QUICK);
    let over = over(app, target.id);
    canvas.faded(over, |c| c.round(&target.rect, R_BOX, tones.common));
    let ink = mix(tones.text3, tones.text, alive);
    canvas.icon(icon, target.rect.center(), size, ink);
}

/// The box of the chosen one of a row, which goes from one to another.
fn pill(app: &mut App, canvas: &mut Canvas<'_>, mine: impl Fn(Id) -> bool, row: usize, ink: Rgb) {
    let all = app.layout.targets.iter().filter(|t| mine(t.id));
    let Some(rect) = all.filter(|t| app.chosen(t.id)).map(|t| t.rect).next() else {
        return;
    };
    let rect = moving(app, |side| Track::Pill(row, side), &rect);
    canvas.round(&rect, R_BOX, ink);
}

/// A rectangle on its way to another.
fn moving(app: &mut App, track: impl Fn(u8) -> Track, to: &Rect) -> Rect {
    let mut side = |n, value| app.motion.to(track(n), value, MOVE);
    Rect::new(side(0, to.x), side(1, to.y), side(2, to.w), side(3, to.h))
}

fn switch(canvas: &mut Canvas<'_>, (x, y): (f32, f32), on: f32, tones: &Tones) {
    let rect = Rect::new(x - 22.0, y - 13.0, 44.0, 26.0);
    canvas.round(&rect, 13.0, mix(tones.off, tones.accent, on));
    let knob = mix(Rgb::from(0xff_ffff), tones.on_accent, on);
    canvas.circle((rect.x + 13.0 + 18.0 * on, y), 9.6, knob);
}

/// How far down something is, when it does not fit.
fn track(canvas: &mut Canvas<'_>, view: &Rect, (at, reach): (f32, f32), ink: Rgb) {
    if reach > 0.0 {
        let room = view.h - 12.0;
        let long = (room * room / (room + reach)).max(24.0);
        let y = view.y + 2.0 + (room - long) * at / reach;
        let x = view.right() - 9.0;
        canvas.round(&Rect::new(x, y, 4.0, long), 2.0, ink);
    }
}

fn bar(app: &App, canvas: &mut Canvas<'_>, tones: &Tones) {
    let layout = &app.layout;
    let place = (layout.scroll, layout.reach);
    track(canvas, &layout.view, place, tones.off);
}

// ------------------------------------------------------------------- terminal

fn terminal(app: &mut App, canvas: &mut Canvas<'_>, tones: &Tones) {
    let mut rect = app.layout.stage;
    let screen = app.screen();
    rect.h = app.motion.to(Track::Tall, rect.h, MOVE);
    // What moved goes under it.
    let above = Rect::new(0.0, rect.y, app.size.0, rect.h + 6.0);
    canvas.fill(&above, tones.bg);
    canvas.round(&rect, R_CARD, screen.terminal);
    canvas.frame(&rect, R_CARD, 1.0, mix(screen.terminal, tones.off, 0.35));
    let now = app.motion.now;
    let (x, y, _, tall) = canvas.snap(&app.layout.stage);
    let place = app.layout.stage;
    let grips = layer(app, Layer::Stage);
    let last = app.stage.segs.iter().map(|s| s.y).max().unwrap_or(0);
    canvas.within(&rect, |canvas| {
        landing(app, canvas, &screen);
        let height = app.stage.cell.map_or(20.0, |c| c.height as f32) / canvas.scale;
        let mut marks: Vec<(Rect, f32, bool)> = Vec::new();
        for target in &grips {
            let Id::Piece(piece) = target.id else {
                continue;
            };
            let key = SegKey::Piece(piece);
            let (Some(at), Some(goes)) = (app.stage.at(key, now), app.stage.place(piece)) else {
                continue;
            };
            let near = over(app, target.id).max(on(app, target.id));
            if app.drag.as_ref().is_some_and(|d| d.piece == piece) {
                continue;
            }
            let long = goes.2 as f32 / canvas.scale;
            let letters = Rect::new(
                place.x + at.0 / canvas.scale,
                place.y + at.1 / canvas.scale,
                long,
                height,
            );
            let around = Rect::new(letters.x - 8.0, letters.y - 5.0, long + 16.0, height + 10.0);
            canvas.faded(near, |c| {
                let ink = mix(screen.terminal, screen.accent, 0.20);
                c.round(&around, 9.0, ink);
            });
            marks.push((letters, near, goes.1 == last));
        }
        let held = app.drag.as_ref().map(|d| d.piece);
        let typed = app.typed();
        app.stage.draw(
            canvas,
            &mut app.fonts,
            (x, y),
            &screen,
            now,
            (typed, held),
            tall,
        );
        cursor(app, canvas, &place, height, typed, &screen);
        // What says that it can be taken: under it, or over it if there is
        // another row there.
        for (letters, near, last) in marks {
            let y = if last {
                letters.bottom() + 11.0
            } else {
                letters.y - 11.0
            };
            let ink = mix(screen.text2, screen.accent, near);
            for n in 0..6u8 {
                let (row, column) = (f32::from(n / 3), f32::from(n % 3));
                let x = letters.center().0 + (column - 1.0) * 6.0;
                canvas.circle((x, y + (row - 0.5) * 6.0), 1.6 + 0.4 * near, ink);
            }
        }
    });
    if app.drag.is_none() {
        let fonts = &mut app.fonts;
        app.stage
            .draw_flying(canvas, fonts, ((x, y), tall), &screen, now);
    }
}

/// After what is written.
fn cursor(
    app: &App,
    canvas: &mut Canvas<'_>,
    place: &Rect,
    height: f32,
    typed: usize,
    screen: &Tones,
) {
    let at = app.stage.at(SegKey::Command, app.motion.now);
    let (Some((x, y)), Some(cell)) = (at, app.stage.cell) else {
        return;
    };
    let x = place.x + (x + (typed as i32 * cell.width) as f32) / canvas.scale;
    let y = place.y + y / canvas.scale;
    let rect = Rect::new(x + 1.0, y + 2.0, 2.0, height - 4.0);
    let seen = app.stage.seen(SegKey::Command, app.motion.now);
    canvas.faded(seen, |canvas| canvas.fill(&rect, screen.text2));
}

/// Where the piece in the hand would go.
fn landing(app: &mut App, canvas: &mut Canvas<'_>, screen: &Tones) {
    let Some(rect) = app.landing() else { return };
    let around = Rect::new(rect.x - 8.0, rect.y - 6.0, rect.w + 16.0, rect.h + 12.0);
    // From one side to the other it does not go over what is between them.
    let side = match app.drag.as_ref().and_then(|d| d.to) {
        Some(To::Slot(side, _)) => side as u8,
        _ => return,
    };
    let around = moving(app, |n| Track::Slot(side * 5 + n), &around);
    let seen = app.motion.from(Track::Slot(side * 5 + 4), 0.0, 1.0, MOVE);
    canvas.faded(seen, |canvas| {
        canvas.round(&around, 10.0, mix(screen.terminal, screen.accent, 0.16));
        canvas.frame(&around, 10.0, 1.5, mix(screen.terminal, screen.accent, 0.7));
    });
}

/// The piece in the hand, over everything.
fn held(app: &mut App, canvas: &mut Canvas<'_>, tones: &Tones) {
    let Some((_, (x, y), cells)) = app.held() else {
        return;
    };
    let Some(cell) = app.stage.cell else { return };
    let scale = canvas.scale;
    let lifted = app.motion.from(Track::Drag, 0.0, 1.0, QUICK);
    let size = (
        (stage::long(&cells) as i32 * cell.width) as f32 / scale,
        cell.height as f32 / scale,
    );
    let rect = Rect::new(x - 12.0, y - 9.0, size.0 + 24.0, size.1 + 18.0);
    let out = app.drag.as_ref().and_then(|d| d.to) == Some(To::Out);
    let out = app
        .motion
        .to(Track::Grip(Piece::Dir), f32::from(out), QUICK);
    let screen = app.screen();
    canvas.shade(&rect, 12.0, lifted * tones.shade());
    canvas.round(&rect, 12.0, mix(screen.terminal, screen.common, 0.8));
    let line = mix(tones.accent, tones.error, out);
    canvas.frame(&rect, 12.0, 2.0, line);
    let place = (
        canvas.px(x) + canvas.origin.0,
        canvas.px(y) + canvas.origin.1,
    );
    canvas.faded(1.0 - 0.45 * out, |canvas| {
        write(canvas, &mut app.fonts, &cells, cell, place, &screen);
    });
    canvas.faded(out, |canvas| {
        let corner = (rect.right() - 2.0, rect.y + 2.0);
        canvas.circle(corner, 11.0, tones.error);
        canvas.icon(Icon::Minus, corner, 13.0, tones.bg);
    });
}

// -------------------------------------------------------------------- content

fn content(app: &mut App, canvas: &mut Canvas<'_>, tones: &Tones, slide: f32) {
    let view = app.layout.view;
    let arrives = app.motion.to(Track::Tiles, 1.0, MOVE);
    let is_tab = |id| matches!(id, Id::Tab(_));
    let origin = canvas.origin;
    canvas.origin.1 += canvas.px(slide);
    pill(app, canvas, is_tab, 1, tones.common);
    let targets = layer(app, Layer::Content);
    let tabs = app.tabs();
    for target in &targets {
        let rect = target.rect;
        if rect.bottom() + slide < view.y || rect.y + slide > view.bottom() {
            continue;
        }
        match target.id {
            Id::Tab(n) => {
                let ink = mix(
                    tones.text2_on,
                    tones.text,
                    on(app, target.id).max(over(app, target.id)),
                );
                let name = tabs.get(n).copied().unwrap_or_default();
                let center = rect.center();
                words(&mut app.fonts, canvas, name, center, Anchor::Middle, ink);
            }
            Id::Search => {
                let text = app.search.clone();
                let empty = in_ours(["Buscar", "Search"]);
                let writing = app.focus == Some(Id::Search);
                let base = tones.pane;
                // What forgets it is inside of it.
                let mut whole = *target;
                if let Some(clear) = app.layout.rect(Id::Clear) {
                    whole.rect.w = clear.right() - rect.x;
                }
                field(app, canvas, &whole, (&text, empty), writing, base, tones);
            }
            Id::Clear => {
                let ink = mix(tones.text2_on, tones.text, over(app, target.id));
                canvas.icon(Icon::Close, rect.center(), 14.0, ink);
            }
            Id::Toggle(piece) => {
                let before = canvas.origin;
                canvas.origin.1 += canvas.px((1.0 - arrives) * 12.0);
                canvas.faded(arrives, |canvas| tile(app, canvas, piece, &rect, tones));
                canvas.origin = before;
            }
            Id::More => {
                let icon = if app.more { Icon::Up } else { Icon::Down };
                let text = more_or_less(app.more);
                named(app, canvas, target, (text, icon), tones.pane, tones);
            }
            Id::Reset => {
                let text = in_ours(["Restablecer", "Reset"]);
                named(app, canvas, target, (text, Icon::Reset), tones.pane, tones);
            }
            id => {
                let seen = detail(app, id, false);
                canvas.faded(seen, |canvas| {
                    control(app, canvas, target, tones.pane, tones);
                });
            }
        }
    }
    let ends = app.controls.len();
    marks(app, canvas, 0..ends, Layer::Content, tones);
    names(app, canvas, Layer::Content, tones);
    if app.nothing_found()
        && let Some(search) = app.layout.rect(Id::Search)
    {
        let text = in_ours(["Sin resultados", "Nothing found"]);
        let place = (EDGE + 8.0, search.bottom() + 40.0);
        let ink = tones.text2_on;
        words(&mut app.fonts, canvas, text, place, Anchor::Left, ink);
    }
    canvas.origin = origin;
}

fn more_or_less(more: bool) -> &'static str {
    in_ours(if more {
        ["Menos", "Less"]
    } else {
        ["Más", "More"]
    })
}

/// A button with its name and a drawing.
fn named(
    app: &mut App,
    canvas: &mut Canvas<'_>,
    target: &Target,
    (text, icon): (&str, Icon),
    base: Rgb,
    tones: &Tones,
) {
    let over = over(app, target.id);
    let rect = target.rect;
    canvas.round(&rect, R_BOX, mix(base, tones.hover, over * 0.7));
    let ink = if app.enabled(target.id) {
        tones.text
    } else {
        tones.text3
    };
    let y = rect.center().1;
    canvas.icon(icon, (rect.x + 24.0, y), 17.0, ink);
    let place = (rect.x + 42.0, y);
    words(&mut app.fonts, canvas, text, place, Anchor::Left, ink);
}

/// The names of what there is to choose.
fn names(app: &mut App, canvas: &mut Canvas<'_>, layer: Layer, tones: &Tones) {
    for (n, place) in app.layout.names.clone() {
        let mine = app
            .layout
            .targets
            .iter()
            .find(|t| of(t.id) == Some(n))
            .is_some_and(|t| t.layer == layer);
        if let Some(control) = app.controls.get(n).filter(|_| mine) {
            let ink = if control.look == Look::Wide {
                tones.text
            } else {
                tones.text2_on
            };
            let title = control.title;
            words(&mut app.fonts, canvas, title, place, Anchor::Left, ink);
        }
    }
}

/// Which of what there is to choose something is of.
pub const fn of(id: Id) -> Option<usize> {
    match id {
        Id::Choice(n, _)
        | Id::Switch(n)
        | Id::Auto(n)
        | Id::Field(n)
        | Id::Less(n)
        | Id::Bigger(n) => Some(n),
        _ => None,
    }
}

/// The line around the chosen one of each row, which goes from one to another.
fn marks(
    app: &mut App,
    canvas: &mut Canvas<'_>,
    rows: std::ops::Range<usize>,
    layer: Layer,
    tones: &Tones,
) {
    for n in rows {
        let look = app.controls[n].look;
        if look == Look::Dots {
            continue;
        }
        let mine = |t: &&Target| {
            matches!(t.id, Id::Choice(m, _) | Id::Field(m) if m == n) && t.layer == layer
        };
        let all = app.layout.targets.iter().filter(mine);
        let chosen = all.filter(|t| app.chosen(t.id)).map(|t| t.rect).next();
        let Some(rect) = chosen else { continue };
        let rect = moving(app, |side| Track::Pill(ROWS + n, side), &rect);
        canvas.frame(&rect, R_BOX, 2.0, tones.accent);
    }
}

/// How much of something is seen: what comes with "more" does not come all at
/// once.
fn detail(app: &mut App, id: Id, pop: bool) -> f32 {
    if of(id).is_some_and(|n| app.detail(n)) {
        app.motion.to(Track::Detail(pop), 1.0, MOVE)
    } else {
        1.0
    }
}

/// Something to choose, or one of its answers. `base` is the color of a box.
fn control(app: &mut App, canvas: &mut Canvas<'_>, target: &Target, base: Rgb, tones: &Tones) {
    let Some(control) = of(target.id).and_then(|n| app.controls.get(n)) else {
        return;
    };
    let control: Control = control.clone();
    let rect = target.rect;
    let (cx, cy) = rect.center();
    let near = over(app, target.id);
    let lit = mix(base, tones.hover, near * 0.7);
    match target.id {
        Id::Choice(_, at) => {
            let Some(face) = control.faces.get(at) else {
                return;
            };
            let is = on(app, target.id);
            answer(app, canvas, (face, &rect), (near, is), (base, lit), tones);
            if control.look == Look::Lines {
                canvas.frame(&rect, R_BOX, 1.0, mix(tones.line, tones.hover, near));
            }
        }
        // It is drawn with its switch, which it is inside of.
        Id::Auto(_) => {}
        Id::Switch(n) if control.look == Look::Cell => {
            let is = on(app, target.id);
            canvas.round(&rect, R_BOX, lit);
            if let Some(back) = app.layout.rect(Id::Auto(n)) {
                let near = over(app, Id::Auto(n));
                canvas.faded(near, |c| {
                    c.round(&back.inset(4.0), R_BOX, tones.hover);
                });
                let ink = mix(tones.text2_on, tones.text, near);
                canvas.icon(Icon::Reset, back.center(), 17.0, ink);
            }
            if let Some(Face::Drawn(cells)) = control.faces.first() {
                let place = (rect.x + 16.0, cy);
                letters(&mut app.fonts, canvas, cells, DRAWN, place, tones);
            }
            if let Some(Face::Name(name)) = control.faces.first() {
                let place = (rect.x + 16.0, cy);
                let ink = tones.text;
                words(&mut app.fonts, canvas, name, place, Anchor::Left, ink);
            }
            switch(canvas, (rect.right() - 34.0, cy), is, tones);
        }
        Id::Switch(_) => {
            let is = on(app, target.id);
            if control.look == Look::Wide {
                let around = Rect::new(rect.x - 8.0, rect.y, rect.w + 16.0, rect.h);
                canvas.faded(near * 0.7, |c| c.round(&around, R_BOX, tones.hover));
                switch(canvas, (rect.right() - 22.0, cy), is, tones);
                return;
            }
            canvas.round(&rect, R_BOX, lit);
            switch(canvas, (cx, cy), is, tones);
        }
        Id::Field(n) => {
            let draft = match &app.draft {
                Some((m, text)) if *m == n => Some(text.clone()),
                _ => None,
            };
            let writing = draft.is_some();
            let text = match (draft, &control.ask.takes) {
                (Some(text), _) => text,
                (None, What::Text(text)) => text.clone(),
                _ => String::new(),
            };
            // Nobody has said another one: what there is, or that there can be.
            let empty = match control.ask.key.as_str() {
                "sign-root" => "#",
                // Its name is beside it, and there is nothing it could be
                // another of.
                key if key.starts_with("piece.") && !key.ends_with(".icon") => "",
                _ => in_ours(["Otro", "Other"]),
            };
            field(app, canvas, target, (&text, empty), writing, base, tones);
        }
        Id::Less(n) | Id::Bigger(n) => {
            canvas.round(&rect, R_BOX, lit);
            let ink = if app.enabled(target.id) {
                tones.text
            } else {
                tones.text3
            };
            let less = matches!(target.id, Id::Less(_));
            let icon = if less { Icon::Minus } else { Icon::Plus };
            canvas.icon(icon, (cx, cy), 17.0, ink);
            if let (true, Some((now, _))) = (less, app.number(n)) {
                let place = (rect.right() + 4.0 + ROW / 2.0, cy);
                let text = now.to_string();
                words(
                    &mut app.fonts,
                    canvas,
                    &text,
                    place,
                    Anchor::Middle,
                    tones.text,
                );
            }
        }
        _ => {}
    }
}

/// An answer, drawn as what it gives.
fn answer(
    app: &mut App,
    canvas: &mut Canvas<'_>,
    (face, rect): (&Face, &Rect),
    (near, is): (f32, f32),
    (base, lit): (Rgb, Rgb),
    tones: &Tones,
) {
    let center = rect.center();
    let under = mix(lit, mix(base, tones.accent, 0.14), is);
    match face {
        Face::Name(name) => {
            canvas.round(rect, R_BOX, under);
            let ink = tones.text;
            words(&mut app.fonts, canvas, name, center, Anchor::Middle, ink);
        }
        Face::Icon(icon) => {
            canvas.round(rect, R_BOX, under);
            let small = matches!(icon, Icon::Nothing);
            let size = if small { 18.0 } else { 25.0 };
            let ink = if small { tones.text2_on } else { tones.text };
            canvas.icon(*icon, center, size, ink);
        }
        Face::Sketch(which) => {
            canvas.round(rect, R_BOX, under);
            sketch(canvas, *which, center, tones);
        }
        Face::Named(color, name) => {
            canvas.round(rect, R_BOX, under);
            canvas.circle((rect.x + 22.0, center.1), 8.0, *color);
            let place = (rect.x + 38.0, center.1);
            let ink = tones.text;
            words(&mut app.fonts, canvas, name, place, Anchor::Left, ink);
        }
        Face::Stack(rows) => {
            ground(canvas, rect, (near, is), tones);
            let cell = app.fonts.cell(SAMPLE * canvas.scale, 0, 1);
            let tall = cell.height as f32 / canvas.scale;
            let top = center.1 - tall * (rows.len() as f32 - 1.0) / 2.0;
            canvas.within(&rect.inset(4.0), |canvas| {
                for (n, row) in rows.iter().enumerate() {
                    let place = (rect.x + 14.0, top + n as f32 * tall);
                    letters(&mut app.fonts, canvas, row, SAMPLE, place, tones);
                }
            });
        }
        Face::Drawn(cells) => {
            ground(canvas, rect, (near, is), tones);
            let size = letters_of(cells);
            let cell = app.fonts.cell(size * canvas.scale, 0, 1);
            let wide = (stage::long(cells) as i32 * cell.width) as f32 / canvas.scale;
            // Only what is alone in its box is in the middle of it.
            let room = rect.w - wide;
            let long = rect.w > 300.0;
            let x = rect.x + if long { 18.0 } else { (room / 2.0).max(8.0) };
            canvas.within(&rect.inset(4.0), |canvas| {
                letters(&mut app.fonts, canvas, cells, size, (x, center.1), tones);
            });
        }
        Face::Hue(color, follows) => {
            canvas.circle(center, 18.0 + near, mix(tones.bg, tones.text, is));
            canvas.circle(center, 15.5 + near, mix(tones.bg, base, 0.5));
            canvas.circle(center, 13.0 + near, *color);
            if let Some(icon) = follows {
                let dark = Rgb::from(0x08_111f);
                let light = Rgb::from(0xff_ffff);
                let reads = color.contrast(dark) >= color.contrast(light);
                let ink = if reads { dark } else { light };
                canvas.icon(*icon, center, 14.0, ink);
            }
        }
        Face::Palette {
            name,
            ground,
            letter,
            colors,
        } => {
            canvas.round(rect, R_BOX, *ground);
            canvas.frame(rect, R_BOX, 1.0, mix(tones.line, tones.text2, near));
            let place = (rect.x + 16.0, rect.y + 24.0);
            words(&mut app.fonts, canvas, name, place, Anchor::Left, *letter);
            let step = ((rect.w - 46.0) / (colors.len() as f32 - 1.0)).min(20.0);
            for (n, color) in colors.iter().enumerate() {
                let x = rect.x + 23.0 + n as f32 * step;
                canvas.circle((x, rect.y + 52.0), 7.0, *color);
            }
        }
    }
}

/// What the terminal draws is over its own background, for a quiet one to be
/// seen.
fn ground(canvas: &mut Canvas<'_>, rect: &Rect, (near, is): (f32, f32), tones: &Tones) {
    let lit = mix(tones.terminal, tones.hover, near * 0.5);
    // Over white, any color would hide the quiet ones.
    let tint = if tones.dark { 0.08 * is } else { 0.0 };
    canvas.round(rect, R_BOX, mix(lit, tones.accent, tint));
    canvas.frame(rect, R_BOX, 1.0, mix(tones.terminal, tones.off, 0.55));
}

/// How the lines of a prompt are, with a bar for each thing in it.
fn sketch(canvas: &mut Canvas<'_>, which: Sketch, (cx, cy): (f32, f32), tones: &Tones) {
    let (quiet, strong) = (tones.text2, tones.accent);
    let mut bar = |x: f32, y: f32, w: f32, ink| {
        canvas.round(&Rect::new(cx + x, cy + y - 2.0, w, 4.0), 2.0, ink);
    };
    // Its pieces, and the line where one writes.
    let mut pieces = |x: f32, y: f32| {
        bar(x, y, 15.0, strong);
        bar(x + 19.0, y, 10.0, strong);
    };
    let write = |canvas: &mut Canvas<'_>, x: f32, y: f32| {
        let at = (cx + x + 4.0, cy + y);
        canvas.icon(Icon::Forward, at, 13.0, tones.text);
        let line = Rect::new(cx + x + 12.0, cy + y - 2.0, 13.0, 4.0);
        canvas.round(&line, 2.0, quiet);
    };
    match which {
        Sketch::One => {
            pieces(-30.0, 0.0);
            write(canvas, 4.0, 0.0);
            return;
        }
        Sketch::Above => {
            pieces(-24.0, -7.0);
            write(canvas, -27.0, 7.0);
            return;
        }
        Sketch::Below => {
            pieces(-24.0, 8.0);
            write(canvas, -27.0, -7.0);
            return;
        }
        _ => {}
    }
    pieces(-15.0, -6.0);
    write(canvas, -17.0, 7.0);
    let line = |canvas: &mut Canvas<'_>, x: f32, y: f32, w: f32, h: f32, ink| {
        canvas.fill(&Rect::new(cx + x, cy + y, w, h), ink);
    };
    if matches!(which, Sketch::Left | Sketch::Both) {
        line(canvas, -24.0, -7.0, 2.0, 15.0, tones.text2_on);
        line(canvas, -24.0, -7.0, 6.0, 2.0, tones.text2_on);
        line(canvas, -24.0, 6.0, 6.0, 2.0, tones.text2_on);
    }
    if matches!(which, Sketch::Right | Sketch::Both) {
        line(canvas, 22.0, -7.0, 2.0, 15.0, tones.text2_on);
        line(canvas, 18.0, -7.0, 6.0, 2.0, tones.text2_on);
        line(canvas, 18.0, 6.0, 6.0, 2.0, tones.text2_on);
    }
    if which == Sketch::Rail {
        line(canvas, -25.0, -10.0, 4.0, 21.0, strong);
    }
    if which == Sketch::Rule {
        line(canvas, -27.0, -15.0, 54.0, 2.0, tones.text2_on);
    }
}

/// Somewhere to write.
fn field(
    app: &mut App,
    canvas: &mut Canvas<'_>,
    target: &Target,
    (text, empty): (&str, &str),
    writing: bool,
    base: Rgb,
    tones: &Tones,
) {
    let rect = target.rect;
    let near = over(app, target.id);
    let is = on(app, target.id);
    let lit = mix(base, tones.hover, near * 0.7);
    canvas.round(&rect, R_BOX, mix(lit, mix(base, tones.accent, 0.14), is));
    canvas.frame(&rect, R_BOX, 1.0, mix(base, tones.off, 0.7));
    let y = rect.center().1;
    let mut x = rect.x + 16.0;
    let icon = if target.id == Id::Search {
        Icon::Search
    } else {
        Icon::Pencil
    };
    canvas.icon(icon, (x + 6.0, y), 16.0, tones.text2_on);
    x += 23.0;
    // Between the drawing and what forgets it, if it has that.
    let clear = app.layout.rect(Id::Clear);
    let clear = clear.filter(|_| target.id == Id::Search);
    let end = clear.map_or(rect.right() - 5.0, |clear| clear.x);
    let room = Rect::new(x - 2.0, rect.y + 5.0, end - x + 2.0, rect.h - 10.0);
    canvas.within(&room, |canvas| {
        if text.is_empty() && !writing {
            let ink = tones.text2_on;
            words(&mut app.fonts, canvas, empty, (x, y), Anchor::Left, ink);
            return;
        }
        // What goes to the terminal is written in its letters: the drawings of
        // its font are not in the others.
        let cells = read(text);
        let mono = target.id != Id::Search;
        let wide = if mono {
            let cell = app.fonts.cell(DRAWN * canvas.scale, 0, 1);
            (stage::long(&cells) as i32 * cell.width) as f32 / canvas.scale
        } else {
            long(&mut app.fonts, canvas, text)
        };
        // The end of what is long is what one is writing.
        let x = x - (x + wide + 9.0 - end).max(0.0);
        if mono {
            letters(&mut app.fonts, canvas, &cells, DRAWN, (x, y), tones);
        } else {
            let ink = tones.text;
            words(&mut app.fonts, canvas, text, (x, y), Anchor::Left, ink);
        }
        if writing {
            let caret = Rect::new(x + wide + 2.0, y - 10.0, 2.0, 20.0);
            canvas.round(&caret, 1.0, tones.accent);
        }
    });
    if writing {
        canvas.frame(&rect, R_BOX, 2.0, tones.accent);
    }
}

// --------------------------------------------------------------------- pieces

/// The drawing of a piece: its own, or the one it has in the terminal.
fn piece_icon(
    app: &mut App,
    canvas: &mut Canvas<'_>,
    piece: Piece,
    (cx, cy): (f32, f32),
    ink: Rgb,
) {
    let icon = match piece {
        Piece::Result => Icon::Ended,
        Piece::Took => Icon::Result,
        Piece::Machine => Icon::Machine,
        Piece::Dir => Icon::Folder,
        Piece::Git => Icon::Git,
        Piece::Vpn => Icon::Vpn,
        Piece::Target => Icon::Target,
        _ => {
            let sign = nosh_prompt::piece::kind(piece)
                .icon
                .of(Charset::Nerd, false);
            let side = canvas.px(19.0);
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
    canvas.icon(icon, (cx, cy), 20.0, ink);
}

/// In so many cells, with something in the place of what does not fit.
fn shortened(mut cells: Vec<Glyph>, most: usize) -> Vec<Glyph> {
    if stage::long(&cells) > most {
        cells.truncate(most.saturating_sub(1));
        let last = cells.last().copied().unwrap_or(BLANK);
        cells.push(Glyph { c: '…', ..last });
    }
    cells
}

/// The box of a piece: what it is, what it says, and its switch.
fn tile(app: &mut App, canvas: &mut Canvas<'_>, piece: Piece, rect: &Rect, tones: &Tones) {
    let id = Id::Toggle(piece);
    let (near, is) = (over(app, id), on(app, id));
    canvas.round(rect, R_BOX, mix(tones.pane, tones.common, near));
    let ink = mix(tones.text2_on, tones.text, is.max(near));
    let y = rect.center().1;
    piece_icon(app, canvas, piece, (rect.x + 26.0, y), ink);
    switch(canvas, (rect.right() - 36.0, y), is, tones);
    let room = Rect::new(rect.x + 46.0, rect.y, rect.w - 46.0 - 66.0, rect.h);
    canvas.within(&room, |canvas| {
        let sample = app.sample(piece).to_vec();
        let (x, low) = sample_at(rect);
        // It says what one writes, and nothing is written.
        let blank = sample.is_empty();
        let high = rect.y + 21.0;
        if blank {
            canvas.icon(Icon::Pencil, (x + 7.0, low), 14.0, ink);
        }
        let name = name_of(piece);
        words(
            &mut app.fonts,
            canvas,
            name,
            (x, high),
            Anchor::Left,
            tones.text,
        );
        // In the hand, it is not here.
        let held = app.drag.as_ref().is_some_and(|d| d.piece == piece);
        let seen = if held {
            0.0
        } else {
            0.62 + 0.38 * is.max(near)
        };
        let cell = app.fonts.cell(SAMPLE * canvas.scale, 0, 1);
        let most = (canvas.px(room.right() - x) / cell.width).max(1) as usize;
        let sample = shortened(sample, most);
        canvas.faded(seen, |canvas| {
            letters(&mut app.fonts, canvas, &sample, SAMPLE, (x, low), tones);
        });
    });
}

/// The options of the piece that is open, over everything.
fn options(app: &mut App, canvas: &mut Canvas<'_>, tones: &Tones) {
    let (Some(rect), Some(piece)) = (app.layout.pop, app.open) else {
        return;
    };
    let seen = app.motion.to(Track::Pop, 1.0, 0.18);
    let (ground, base) = if tones.dark {
        (
            mix(tones.pane, tones.common, 0.55),
            mix(tones.common, tones.hover, 0.35),
        )
    } else {
        (tones.bg, tones.pane)
    };
    let origin = canvas.origin;
    canvas.origin.1 -= canvas.px((1.0 - seen) * 12.0);
    canvas.faded(seen, |canvas| {
        canvas.shade(&rect, 20.0, tones.shade());
        canvas.round(&rect, 20.0, ground);
        canvas.frame(&rect, 20.0, 1.0, mix(ground, tones.off, 0.7));
        let targets = layer(app, Layer::Pop);
        let y = rect.y + 8.0 + ROW / 2.0;
        piece_icon(app, canvas, piece, (rect.x + 30.0, y), tones.text);
        let place = (rect.x + 52.0, y);
        let name = name_of(piece);
        canvas.text(
            &mut app.fonts,
            name,
            Voice::Bold,
            17.0,
            place,
            Anchor::Left,
            tones.text,
        );
        for target in &targets {
            match target.id {
                Id::Off(_) => {
                    let near = over(app, target.id);
                    let is = on(app, target.id);
                    canvas.faded(near * 0.7, |c| c.round(&target.rect, R_BOX, tones.hover));
                    switch(canvas, target.rect.center(), is, tones);
                }
                Id::Own(_) if app.enabled(target.id) => {
                    button(app, canvas, target, Icon::Reset, 19.0, tones);
                }
                _ => {}
            }
        }
        let view = app.layout.pop_view;
        canvas.within(&view, |canvas| {
            for target in &targets {
                match target.id {
                    Id::Off(_) | Id::Own(_) => {}
                    Id::Rest => {
                        let icon = if app.rest { Icon::Up } else { Icon::Down };
                        let text = more_or_less(app.rest);
                        named(app, canvas, target, (text, icon), base, tones);
                    }
                    id => {
                        let seen = detail(app, id, true);
                        canvas.faded(seen, |canvas| {
                            control(app, canvas, target, base, tones);
                        });
                    }
                }
            }
            let ends = app.controls.len();
            marks(app, canvas, 0..ends, Layer::Pop, tones);
            names(app, canvas, Layer::Pop, tones);
        });
        let place = (app.layout.pop_scroll, app.layout.pop_reach);
        track(canvas, &view, place, tones.off);
    });
    canvas.origin = origin;
}

/// The mark of the keyboard, which goes from one thing to another.
fn focus(app: &mut App, canvas: &mut Canvas<'_>, id: Id, slide: f32, tones: &Tones) {
    // What is being written in has its own.
    if id == Id::Search || app.draft.is_some() {
        return;
    }
    let Some(target) = app.layout.target(id).copied() else {
        return;
    };
    let clip = match target.layer {
        Layer::Content => app.layout.view,
        Layer::Pop if !matches!(id, Id::Off(_) | Id::Own(_)) => app.layout.pop_view,
        _ => Rect::new(0.0, 0.0, app.size.0, app.size.1),
    };
    let slide = if target.layer == Layer::Content {
        slide
    } else {
        0.0
    };
    let rect = target.rect.moved(0.0, slide).inset(-3.0);
    let rect = moving(app, Track::Focus, &rect);
    canvas.within(&clip.inset(-3.0), |canvas| {
        canvas.frame(&rect, R_BOX + 3.0, 2.5, tones.accent);
    });
}
