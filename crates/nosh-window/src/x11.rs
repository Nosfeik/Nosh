//! The window on X11: i3, and any other window manager.
//!
//! Square and without a shadow: there the window manager puts the frame, or
//! nobody wants one.

use crate::app::{App, Cursor, Reply};
use crate::layout::{LEAST_SIZE, SIZE};
use crate::watch::Watch;
use crate::{Frame, Mods, keymap, poll};
use std::error::Error;
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::properties::WmSizeHints;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ClientMessageEvent, ConnectionExt, CreateGCAux,
    CreateWindowAux, EventMask, Gcontext, ImageFormat, ImageOrder, KeyButMask, PropMode,
    WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT, CURRENT_TIME, atom_manager, cursor};

atom_manager! {
    Atoms: AtomsCookie {
        WM_PROTOCOLS,
        WM_DELETE_WINDOW,
        _NET_WM_NAME,
        _NET_WM_MOVERESIZE,
        _NET_WM_STATE,
        _NET_WM_STATE_MAXIMIZED_HORZ,
        _NET_WM_STATE_MAXIMIZED_VERT,
        _MOTIF_WM_HINTS,
        UTF8_STRING,
        CLIPBOARD,
        NOSH_PASTE,
    }
}

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const NOTCH: f32 = 60.0;
const DOUBLE: Duration = Duration::from_millis(400);
/// Between two frames of something that moves.
const FRAME: Duration = Duration::from_millis(6);

struct Window {
    app: App,
    connection: RustConnection,
    root: u32,
    id: u32,
    gc: Gcontext,
    depth: u8,
    atoms: Atoms,
    /// The arrow, the hand, the closed hand and the one of text.
    cursors: [u32; 4],
    cursor: Option<Cursor>,
    scale: f32,
    size: (u16, u16),
    pixels: Vec<u8>,
    letters: keymap::Letters,
    /// The last key that was let go, and when: a repeated one goes up and
    /// down at the same time.
    up: (u8, u32),
    clicked: Option<Instant>,
    done: bool,
}

pub fn run(app: App, ready: impl FnOnce()) -> Result<()> {
    let mut window = Window::new(app)?;
    let mut watch = Watch::new(window.app.watched());
    let mut ready = Some(ready);
    let start = Instant::now();
    while !window.done {
        window.app.tick(start.elapsed().as_secs_f64());
        while let Some(event) = window.connection.poll_for_event()? {
            window.event(&event)?;
        }
        if window.done {
            break;
        }
        if window.app.dirty {
            window.paint()?;
            if let Some(ready) = ready.take() {
                ready();
            }
            // What arrived meanwhile is already in this side.
            if !window.app.moving() {
                continue;
            }
        }
        window.connection.flush()?;
        let screen = window.connection.stream().as_raw_fd();
        // Nobody says here when a frame is seen.
        let wait = if window.app.moving() {
            Some(FRAME)
        } else {
            let late = window.app.wake();
            late.map(|at| Duration::from_secs_f64((at - start.elapsed().as_secs_f64()).max(0.0)))
        };
        let [_, files] = poll::poll([screen, watch.fd().unwrap_or(-1)], wait);
        if files && watch.changed() {
            window.app.reload();
        }
        if std::mem::take(&mut window.app.wrote) {
            watch.look();
        }
    }
    Ok(())
}

impl Window {
    fn new(mut app: App) -> Result<Self> {
        let (connection, number) = x11rb::connect(None)?;
        let setup = connection.setup();
        let screen = &setup.roots[number];
        let (root, depth) = (screen.root, screen.root_depth);
        let whole = setup
            .pixmap_formats
            .iter()
            .any(|f| f.depth == depth && f.bits_per_pixel == 32);
        if !whole || setup.image_byte_order != ImageOrder::LSB_FIRST {
            return Err("a screen with other colors".into());
        }
        let room = (screen.width_in_pixels, screen.height_in_pixels);
        let database = x11rb::resource_manager::new_from_default(&connection)?;
        let dpi: Option<f32> = database.get_value("Xft.dpi", "")?;
        let scale = dpi.map_or(1.0, |dpi| (dpi / 96.0).clamp(1.0, 4.0));
        let real = |logical: f32| (logical * scale).round() as u16;
        let size = (real(SIZE.0).min(room.0), real(SIZE.1).min(room.1));
        let atoms = Atoms::new(&connection)?.reply()?;
        let id = connection.generate_id()?;
        let events = EventMask::EXPOSURE
            | EventMask::STRUCTURE_NOTIFY
            | EventMask::POINTER_MOTION
            | EventMask::BUTTON_PRESS
            | EventMask::BUTTON_RELEASE
            | EventMask::LEAVE_WINDOW
            | EventMask::KEY_PRESS
            | EventMask::KEY_RELEASE;
        connection.create_window(
            COPY_DEPTH_FROM_PARENT,
            id,
            root,
            ((room.0 - size.0) / 2) as i16,
            ((room.1 - size.1) / 2) as i16,
            size.0,
            size.1,
            0,
            WindowClass::INPUT_OUTPUT,
            COPY_FROM_PARENT,
            &CreateWindowAux::new().event_mask(events),
        )?;
        let replace = PropMode::REPLACE;
        let text = AtomEnum::STRING;
        connection.change_property8(replace, id, AtomEnum::WM_NAME, text, b"nosh")?;
        connection.change_property8(replace, id, atoms._NET_WM_NAME, atoms.UTF8_STRING, b"nosh")?;
        connection.change_property8(replace, id, AtomEnum::WM_CLASS, text, b"nosh\0nosh\0")?;
        let close = [atoms.WM_DELETE_WINDOW];
        connection.change_property32(replace, id, atoms.WM_PROTOCOLS, AtomEnum::ATOM, &close)?;
        // No title bar: it has its own.
        let hints = atoms._MOTIF_WM_HINTS;
        connection.change_property32(replace, id, hints, hints, &[2, 0, 0, 0, 0])?;
        let least = (real(LEAST_SIZE.0).into(), real(LEAST_SIZE.1).into());
        WmSizeHints {
            min_size: Some(least),
            ..WmSizeHints::new()
        }
        .set_normal_hints(&connection, id)?;
        let gc = connection.generate_id()?;
        connection.create_gc(gc, id, &CreateGCAux::new().graphics_exposures(0))?;
        let handle = cursor::Handle::new(&connection, number, &database)?.reply()?;
        let cursors = [
            handle.load_cursor(&connection, "left_ptr")?,
            handle.load_cursor(&connection, "hand2")?,
            handle.load_cursor(&connection, "fleur")?,
            handle.load_cursor(&connection, "xterm")?,
        ];
        let letters = letters(&connection)?;
        connection.map_window(id)?;
        connection.flush()?;
        app.resize(
            (f32::from(size.0) / scale, f32::from(size.1) / scale),
            scale,
        );
        app.dirty = false;
        Ok(Self {
            app,
            connection,
            root,
            id,
            gc,
            depth,
            atoms,
            cursors,
            cursor: None,
            scale,
            size,
            pixels: Vec::new(),
            letters,
            up: (0, 0),
            clicked: None,
            done: false,
        })
    }

    fn paint(&mut self) -> Result<()> {
        let (width, height) = self.size;
        let row = usize::from(width) * 4;
        self.pixels.resize(row * usize::from(height), 0);
        self.app
            .draw(&mut self.pixels, width.into(), (0, 0), Frame::Square);
        // As many rows at a time as fit in a request.
        let most = self.connection.maximum_request_bytes().saturating_sub(64);
        let rows = (most / row.max(1)).clamp(1, usize::from(u16::MAX));
        for (n, part) in self.pixels.chunks(rows * row).enumerate() {
            self.connection.put_image(
                ImageFormat::Z_PIXMAP,
                self.id,
                self.gc,
                width,
                (part.len() / row) as u16,
                0,
                (n * rows) as i16,
                0,
                self.depth,
                part,
            )?;
        }
        self.connection.flush()?;
        Ok(())
    }

    fn event(&mut self, event: &Event) -> Result<()> {
        match event {
            Event::Expose(e) if e.count == 0 => self.app.dirty = true,
            Event::ConfigureNotify(e) if (e.width, e.height) != self.size => {
                self.size = (e.width, e.height);
                let real = |side: u16| f32::from(side) / self.scale;
                self.app.resize((real(e.width), real(e.height)), self.scale);
            }
            Event::MotionNotify(e) => {
                self.point(e.event_x, e.event_y);
                self.show_cursor()?;
            }
            Event::LeaveNotify(_) => self.app.leave(),
            Event::ButtonPress(e) => {
                self.point(e.event_x, e.event_y);
                match e.detail {
                    1 => self.pressed(e.root_x, e.root_y)?,
                    4 => self.app.wheel(-NOTCH),
                    5 => self.app.wheel(NOTCH),
                    _ => {}
                }
            }
            Event::ButtonRelease(e) if e.detail == 1 => {
                self.done |= self.app.release() == Reply::Close;
                self.show_cursor()?;
            }
            Event::KeyRelease(e) => self.up = (e.detail, e.time),
            Event::KeyPress(e) => {
                let code = u32::from(e.detail).saturating_sub(8);
                let again = self.up == (e.detail, e.time);
                if again && !keymap::repeats(code) {
                    return Ok(());
                }
                let mods = Mods {
                    shift: e.state.contains(KeyButMask::SHIFT),
                    ctrl: e.state.contains(KeyButMask::CONTROL),
                    alt: e.state.contains(KeyButMask::MOD1),
                };
                if let Some(key) = keymap::key(code, mods.shift, &self.letters) {
                    let reply = self.app.key(key, mods);
                    self.done |= reply == Reply::Close;
                    if reply == Reply::Paste {
                        // Whoever has it says so with an event.
                        let atoms = &self.atoms;
                        let (what, how) = (atoms.CLIPBOARD, atoms.UTF8_STRING);
                        let place = atoms.NOSH_PASTE;
                        self.connection
                            .convert_selection(self.id, what, how, place, e.time)?;
                    }
                }
            }
            Event::SelectionNotify(e) if e.property == self.atoms.NOSH_PASTE => {
                let (any, most) = (AtomEnum::ANY, 1024);
                let cookie = self
                    .connection
                    .get_property(true, self.id, e.property, any, 0, most)?;
                let text = cookie.reply()?.value;
                self.app.paste(&String::from_utf8_lossy(&text));
            }
            Event::MappingNotify(_) => self.letters = letters(&self.connection)?,
            Event::ClientMessage(e) => {
                self.done |= e.data.as_data32()[0] == self.atoms.WM_DELETE_WINDOW;
            }
            Event::DestroyNotify(_) => self.done = true,
            _ => {}
        }
        Ok(())
    }

    fn point(&mut self, x: i16, y: i16) {
        self.app
            .point(f32::from(x) / self.scale, f32::from(y) / self.scale);
    }

    /// The window is moved by its header, and twice on it makes it as big as
    /// the screen.
    fn pressed(&mut self, x: i16, y: i16) -> Result<()> {
        if self.app.press() != Reply::Move {
            return Ok(());
        }
        let now = Instant::now();
        let twice = |before: Instant| now.duration_since(before) < DOUBLE;
        let atoms = &self.atoms;
        let (kind, data) = if self.clicked.is_some_and(twice) {
            self.clicked = None;
            let sides = [
                atoms._NET_WM_STATE_MAXIMIZED_HORZ,
                atoms._NET_WM_STATE_MAXIMIZED_VERT,
            ];
            // 2: the other of what it is now.
            (atoms._NET_WM_STATE, [2, sides[0], sides[1], 1, 0])
        } else {
            self.clicked = Some(now);
            self.app.leave();
            self.connection.ungrab_pointer(CURRENT_TIME)?;
            let (x, y) = (x as u16, y as u16);
            // 8: move.
            (atoms._NET_WM_MOVERESIZE, [x.into(), y.into(), 8, 1, 1])
        };
        let message = ClientMessageEvent::new(32, self.id, kind, data);
        let to = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        self.connection.send_event(false, self.root, to, message)?;
        Ok(())
    }

    fn show_cursor(&mut self) -> Result<()> {
        let cursor = self.app.cursor();
        if self.cursor != Some(cursor) {
            self.cursor = Some(cursor);
            let which = match cursor {
                Cursor::Arrow => self.cursors[0],
                Cursor::Hand | Cursor::Grab => self.cursors[1],
                Cursor::Text => self.cursors[3],
                Cursor::Grabbing => self.cursors[2],
            };
            let change = ChangeWindowAttributesAux::new().cursor(which);
            self.connection.change_window_attributes(self.id, &change)?;
        }
        Ok(())
    }
}

/// What each key writes, in `evdev` numbers.
fn letters(connection: &RustConnection) -> Result<keymap::Letters> {
    let setup = connection.setup();
    let (first, last) = (setup.min_keycode, setup.max_keycode);
    let map = connection
        .get_keyboard_mapping(first, last - first + 1)?
        .reply()?;
    let each = usize::from(map.keysyms_per_keycode).max(1);
    let keys = map.keysyms.chunks(each).enumerate().map(|(at, symbols)| {
        let of = |n: usize| symbols.get(n).copied().and_then(keymap::symbol);
        let code = (at as u32 + u32::from(first)).saturating_sub(8);
        (code, [of(0), of(1)])
    });
    Ok(keymap::Letters::new(keys))
}
