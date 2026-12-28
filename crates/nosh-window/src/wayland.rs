//! The window on a Wayland compositor: GNOME, Hyprland, KDE, Sway.
//!
//! It draws its own border, corners and shadow, and moves and resizes itself
//! by its edges, as GNOME wants of every window. It wakes up only when
//! something happens or is on its way.

use crate::app::{App, Cursor, Mods, Reply};
use crate::keymap;
use crate::layout::{LEAST_SIZE, SIZE};
use crate::view::{Frame, R_WINDOW};
use crate::watch::Watch;
use crate::{poll, shadow};
use memmap2::{MmapMut, MmapOptions};
use std::fs::File;
use std::io::Read;
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::time::{Duration, Instant};
use wayland_client::backend::ObjectId;
use wayland_client::globals::{GlobalList, GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_buffer, wl_callback, wl_compositor, wl_keyboard, wl_pointer, wl_region, wl_registry,
    wl_seat, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::protocol::{wl_data_device, wl_data_device_manager, wl_data_offer};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop, event_created_child,
};
use wayland_protocols::wp::cursor_shape::v1::client::{
    wp_cursor_shape_device_v1::{self, Shape},
    wp_cursor_shape_manager_v1,
};
use wayland_protocols::wp::fractional_scale::v1::client::{
    wp_fractional_scale_manager_v1, wp_fractional_scale_v1,
};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1;
use wayland_protocols::xdg::decoration::zv1::client::{
    zxdg_decoration_manager_v1, zxdg_toplevel_decoration_v1,
};
use wayland_protocols::xdg::shell::client::xdg_toplevel::{self, ResizeEdge};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_wm_base};

/// How far out and in of its edge the window is resized.
const GRAB_OUT: f32 = 8.0;
const GRAB_IN: f32 = 4.0;
const CORNER: f32 = 20.0;
/// How far the header has to be taken for the window to move.
const MOVE: f32 = 4.0;
const DOUBLE: Duration = Duration::from_millis(400);
/// What a notch of the wheel moves, in logical pixels.
const NOTCH: f32 = 60.0;
const LEFT: u32 = 0x110;
const RIGHT: u32 = 0x111;

struct Buffer {
    wl: wl_buffer::WlBuffer,
    map: MmapMut,
    size: (i32, i32),
    /// The compositor is reading it.
    busy: bool,
    /// The shadow it has around, if any.
    shadow: Option<(i32, i32)>,
}

struct Optional {
    viewporter: Option<wp_viewporter::WpViewporter>,
    fractional: Option<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1>,
    cursors: Option<wp_cursor_shape_manager_v1::WpCursorShapeManagerV1>,
    decoration: Option<zxdg_decoration_manager_v1::ZxdgDecorationManagerV1>,
    activation: Option<xdg_activation_v1::XdgActivationV1>,
    data: Option<wl_data_device_manager::WlDataDeviceManager>,
}

struct Window {
    app: App,
    qh: QueueHandle<Self>,
    compositor: wl_compositor::WlCompositor,
    shm: wl_shm::WlShm,
    optional: Optional,
    seat: Option<wl_seat::WlSeat>,
    surface: wl_surface::WlSurface,
    xdg: xdg_surface::XdgSurface,
    toplevel: xdg_toplevel::XdgToplevel,
    viewport: Option<wp_viewport::WpViewport>,

    configured: bool,
    /// What the next configure says.
    asked: ((i32, i32), Vec<xdg_toplevel::State>),
    bounds: (i32, i32),
    /// Its size in logical pixels, without its shadow.
    size: (i32, i32),
    /// The last one it had while it floated.
    loose: (i32, i32),
    floating: bool,
    maximized: bool,
    /// In 120ths.
    scale: u32,
    buffers: Vec<Buffer>,
    /// The last picture is not on the screen yet.
    waiting: bool,
    shown: bool,

    pointer: Option<wl_pointer::WlPointer>,
    shapes: Option<wp_cursor_shape_device_v1::WpCursorShapeDeviceV1>,
    entered: u32,
    shape: Option<Shape>,
    /// Where the pointer is, from the corner of the window; not among the
    /// controls when it is on an edge.
    at: (f32, f32),
    wheel: f32,
    notches: f32,
    /// The header was pressed: with which event, where and when.
    held: Option<(u32, (f32, f32))>,
    clicked: Option<Instant>,

    keyboard: Option<wl_keyboard::WlKeyboard>,
    letters: keymap::Letters,
    mods: Mods,
    /// Every how much a key that is held says it again, and after how much.
    rate: (Duration, Duration),
    repeat: Option<(u32, Instant)>,

    data: Option<wl_data_device::WlDataDevice>,
    /// What the clipboard has, and as what it gives it when it is text; and
    /// the one that is being told about.
    clipboard: Option<wl_data_offer::WlDataOffer>,
    offers: Vec<(ObjectId, String)>,
    /// What is being pasted, as it comes.
    pasting: Option<(File, Vec<u8>)>,
    done: bool,
}

/// How text is called, the best one first.
const TEXT: [&str; 4] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    "STRING",
];
/// More than this is not for a field.
const PASTE: usize = 4096;

pub fn connect() -> Result<Connection, String> {
    Connection::connect_to_env().map_err(|e| e.to_string())
}

/// Opens the window and stays until it is closed. `ready` is called once it
/// is on the screen.
pub fn run(connection: &Connection, app: App, ready: impl FnOnce()) -> Result<(), String> {
    let text = |e: &dyn std::fmt::Display| e.to_string();
    let (globals, mut queue) = registry_queue_init::<Window>(connection).map_err(|e| text(&e))?;
    let qh = queue.handle();
    let mut window = Window::new(app, &globals, &qh).map_err(|e| text(&e))?;
    let mut watch = Watch::new(window.app.watched());
    let mut ready = Some(ready);
    let start = Instant::now();
    while !window.done {
        // What happens now happens at this time, and what moves is where it is
        // by then.
        window.app.tick(start.elapsed().as_secs_f64());
        queue.dispatch_pending(&mut window).map_err(|e| text(&e))?;
        window.paint();
        if window.shown
            && let Some(ready) = ready.take()
        {
            ready();
        }
        if window.done {
            break;
        }
        let Some(guard) = queue.prepare_read() else {
            continue;
        };
        connection.flush().map_err(|e| text(&e))?;
        let now = Instant::now();
        let key = window.repeat.map(|r| r.1.saturating_duration_since(now));
        // While something moves, the compositor says when the next frame is.
        let late = window.app.wake().filter(|_| !window.waiting);
        let late = late.map(|at| {
            let left = at - start.elapsed().as_secs_f64();
            Duration::from_secs_f64(left.max(0.0))
        });
        let wait = [key, late].into_iter().flatten().min();
        let pasting = window.pasting.as_ref().map_or(-1, |p| p.0.as_raw_fd());
        let fds = [
            guard.connection_fd().as_raw_fd(),
            watch.fd().unwrap_or(-1),
            pasting,
        ];
        let [compositor, files, pasted] = poll::poll(fds, wait);
        if compositor {
            guard.read().map_err(|e| text(&e))?;
        } else {
            drop(guard);
        }
        if pasted {
            window.pasted();
        }
        if files && watch.changed() {
            window.app.reload();
        }
        if std::mem::take(&mut window.app.wrote) {
            // The folder of the settings may be new.
            watch.look();
        }
        window.again();
    }
    let _ = connection.flush();
    Ok(())
}

impl Window {
    fn new(
        app: App,
        globals: &GlobalList,
        qh: &QueueHandle<Self>,
    ) -> Result<Self, wayland_client::globals::BindError> {
        let compositor: wl_compositor::WlCompositor = globals.bind(qh, 3..=6, ())?;
        let shm: wl_shm::WlShm = globals.bind(qh, 1..=1, ())?;
        let shell: xdg_wm_base::XdgWmBase = globals.bind(qh, 1..=6, ())?;
        let seat = globals.bind(qh, 4..=8, ()).ok();
        let optional = Optional {
            viewporter: globals.bind(qh, 1..=1, ()).ok(),
            fractional: globals.bind(qh, 1..=1, ()).ok(),
            cursors: globals.bind(qh, 1..=1, ()).ok(),
            decoration: globals.bind(qh, 1..=1, ()).ok(),
            activation: globals.bind(qh, 1..=1, ()).ok(),
            data: globals.bind(qh, 1..=3, ()).ok(),
        };
        let surface = compositor.create_surface(qh, ());
        let xdg = shell.get_xdg_surface(&surface, qh, ());
        let toplevel = xdg.get_toplevel(qh, ());
        toplevel.set_title("nosh".to_owned());
        toplevel.set_app_id("nosh".to_owned());
        toplevel.set_min_size(LEAST_SIZE.0 as i32, LEAST_SIZE.1 as i32);
        if let Some(manager) = &optional.decoration {
            manager
                .get_toplevel_decoration(&toplevel, qh, ())
                .set_mode(zxdg_toplevel_decoration_v1::Mode::ClientSide);
        }
        // Without one of the two, whole scales only.
        let viewport = match (&optional.viewporter, &optional.fractional) {
            (Some(viewporter), Some(fractional)) => {
                fractional.get_fractional_scale(&surface, qh, ());
                Some(viewporter.get_viewport(&surface, qh, ()))
            }
            _ => None,
        };
        surface.commit();
        let size = (SIZE.0 as i32, SIZE.1 as i32);
        Ok(Self {
            app,
            qh: qh.clone(),
            compositor,
            shm,
            optional,
            seat,
            surface,
            xdg,
            toplevel,
            viewport,
            configured: false,
            asked: ((0, 0), Vec::new()),
            bounds: (0, 0),
            size,
            loose: size,
            floating: true,
            maximized: false,
            scale: 120,
            buffers: Vec::new(),
            waiting: false,
            shown: false,
            pointer: None,
            shapes: None,
            entered: 0,
            shape: None,
            at: (-1.0, -1.0),
            wheel: 0.0,
            notches: 0.0,
            held: None,
            clicked: None,
            keyboard: None,
            letters: keymap::Letters::american(),
            mods: Mods::default(),
            rate: (Duration::from_millis(40), Duration::from_millis(400)),
            repeat: None,
            data: None,
            clipboard: None,
            offers: Vec::new(),
            pasting: None,
            done: false,
        })
    }

    fn factor(&self) -> f32 {
        self.scale as f32 / 120.0
    }

    /// The room of the shadow, in logical pixels.
    fn margin(&self) -> i32 {
        if self.floating {
            shadow::margin(self.factor())
        } else {
            0
        }
    }

    // ------------------------------------------------------------ size

    fn configure(&mut self, serial: u32) {
        use xdg_toplevel::State;
        self.xdg.ack_configure(serial);
        let ((width, height), states) = self.asked.clone();
        let on = |state| states.contains(&state);
        self.maximized = on(State::Maximized) || on(State::Fullscreen);
        self.floating = !self.maximized
            && !on(State::TiledLeft)
            && !on(State::TiledRight)
            && !on(State::TiledTop)
            && !on(State::TiledBottom);
        let own = if self.configured {
            self.loose
        } else {
            // As it opens: whole, if the screen has room.
            let fit = |own: i32, room: i32| if room > 0 { own.min(room) } else { own };
            (
                fit(self.loose.0, self.bounds.0),
                fit(self.loose.1, self.bounds.1),
            )
        };
        self.size = (
            if width > 0 { width } else { own.0 },
            if height > 0 { height } else { own.1 },
        );
        if self.floating {
            self.loose = self.size;
        }
        self.configured = true;
        self.fit();
        // Not only when the last one was seen: the compositor waits for it.
        self.waiting = false;
    }

    /// Tells the size to the window and to the compositor.
    fn fit(&mut self) {
        let (width, height) = self.size;
        self.app
            .resize((width as f32, height as f32), self.factor());
        self.app.dirty = true;
        let margin = self.margin();
        self.xdg.set_window_geometry(margin, margin, width, height);
        let whole = (width + 2 * margin, height + 2 * margin);
        match &self.viewport {
            Some(viewport) => viewport.set_destination(whole.0, whole.1),
            None if self.surface.version() >= 3 => {
                self.surface.set_buffer_scale((self.scale / 120) as i32);
            }
            None => {}
        }
        // The shadow lets the pointer through, but for what resizes.
        let out = if self.floating { GRAB_OUT as i32 } else { 0 };
        let input = self.compositor.create_region(&self.qh, ());
        input.add(
            margin - out,
            margin - out,
            width + 2 * out,
            height + 2 * out,
        );
        self.surface.set_input_region(Some(&input));
        input.destroy();
        // What is behind is not worth drawing, out of the round corners.
        let round = if self.floating { R_WINDOW as i32 } else { 0 };
        let opaque = self.compositor.create_region(&self.qh, ());
        opaque.add(margin + round, margin, width - 2 * round, height);
        opaque.add(margin, margin + round, width, height - 2 * round);
        self.surface.set_opaque_region(Some(&opaque));
        opaque.destroy();
    }

    fn rescale(&mut self, scale: u32) {
        if scale != self.scale && scale > 0 {
            self.scale = scale;
            if self.configured {
                self.fit();
            }
        }
    }

    // ------------------------------------------------------------ drawing

    fn paint(&mut self) {
        if !self.configured || self.waiting || !self.app.dirty {
            return;
        }
        let factor = self.factor();
        let real = |logical: i32| (logical as f32 * factor).round() as i32;
        let margin = self.margin();
        let size = (
            real(self.size.0 + 2 * margin),
            real(self.size.1 + 2 * margin),
        );
        let Some(at) = self.buffer(size) else { return };
        let origin = (real(margin), real(margin));
        let inside = (real(self.size.0), real(self.size.1));
        let frame = if self.floating {
            Frame::Shadow
        } else {
            Frame::Square
        };
        let buffer = &mut self.buffers[at];
        if self.floating && buffer.shadow != Some(inside) {
            let radius = R_WINDOW * factor;
            let wide = size.0 as usize;
            shadow::draw(&mut buffer.map, wide, origin, inside, radius, factor);
            buffer.shadow = Some(inside);
        } else if !self.floating {
            buffer.shadow = None;
        }
        self.app.draw(&mut buffer.map, size.0 as u32, origin, frame);
        buffer.busy = true;
        self.surface.attach(Some(&buffer.wl), 0, 0);
        if self.surface.version() >= 4 {
            self.surface.damage_buffer(0, 0, size.0, size.1);
        } else {
            self.surface.damage(0, 0, i32::MAX, i32::MAX);
        }
        self.surface.frame(&self.qh, ());
        self.surface.commit();
        self.waiting = true;
        if !self.shown {
            self.shown = true;
            self.activate();
        }
        self.pointer_shape();
    }

    /// With the token of whoever called this, the window comes to the front.
    fn activate(&self) {
        let token = std::env::var("XDG_ACTIVATION_TOKEN").unwrap_or_default();
        if let (Some(activation), false) = (&self.optional.activation, token.is_empty()) {
            activation.activate(token, &self.surface);
        }
    }

    /// A buffer of that size nobody is reading.
    fn buffer(&mut self, size: (i32, i32)) -> Option<usize> {
        // Those of another size, as soon as they are let go.
        self.buffers.retain(|b| {
            let stays = b.size == size || b.busy;
            if !stays {
                b.wl.destroy();
            }
            stays
        });
        let free = self.buffers.iter().position(|b| b.size == size && !b.busy);
        if free.is_some() {
            return free;
        }
        if self.buffers.iter().filter(|b| b.size == size).count() >= 3 {
            return None;
        }
        let bytes = size.0 * size.1 * 4;
        // SAFETY: the name is a string that lives through the call.
        let fd = unsafe { libc::memfd_create(c"nosh-window".as_ptr(), libc::MFD_CLOEXEC) };
        if fd < 0 {
            return None;
        }
        // SAFETY: it was just opened, and nobody else has it.
        let file = File::from(unsafe { OwnedFd::from_raw_fd(fd) });
        file.set_len(bytes as u64).ok()?;
        // SAFETY: only the compositor has it too, and it only reads.
        let map = unsafe { MmapMut::map_mut(&file) }.ok()?;
        let pool = self.shm.create_pool(file.as_fd(), bytes, &self.qh, ());
        let format = wl_shm::Format::Argb8888;
        let wl = pool.create_buffer(0, size.0, size.1, size.0 * 4, format, &self.qh, ());
        pool.destroy();
        self.buffers.push(Buffer {
            wl,
            map,
            size,
            busy: false,
            shadow: None,
        });
        Some(self.buffers.len() - 1)
    }

    fn released(&mut self, id: &ObjectId) {
        for buffer in &mut self.buffers {
            if buffer.wl.id() == *id {
                buffer.busy = false;
            }
        }
    }

    // ------------------------------------------------------------ pointer

    /// The edge of the window under a point, to resize it.
    fn edge(&self, (x, y): (f32, f32)) -> Option<ResizeEdge> {
        if !self.floating {
            return None;
        }
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        if x > GRAB_IN && y > GRAB_IN && x < w - GRAB_IN && y < h - GRAB_IN {
            return None;
        }
        let side = |v: f32, long: f32| match v {
            v if v < CORNER => -1,
            v if v > long - CORNER => 1,
            _ => 0,
        };
        Some(match (side(x, w), side(y, h)) {
            (-1, -1) => ResizeEdge::TopLeft,
            (1, -1) => ResizeEdge::TopRight,
            (-1, 1) => ResizeEdge::BottomLeft,
            (1, 1) => ResizeEdge::BottomRight,
            (-1, _) => ResizeEdge::Left,
            (1, _) => ResizeEdge::Right,
            (_, -1) => ResizeEdge::Top,
            _ => ResizeEdge::Bottom,
        })
    }

    fn moved(&mut self, x: f64, y: f64) {
        let margin = self.margin() as f32;
        self.at = (x as f32 - margin, y as f32 - margin);
        if let (Some((serial, from)), Some(seat)) = (self.held, &self.seat)
            && (self.at.0 - from.0).hypot(self.at.1 - from.1) > MOVE
        {
            self.toplevel._move(seat, serial);
            (self.held, self.clicked) = (None, None);
            self.app.leave();
            return;
        }
        if self.edge(self.at).is_some() {
            self.app.leave();
        } else {
            self.app.point(self.at.0, self.at.1);
        }
        self.pointer_shape();
    }

    fn pressed(&mut self, serial: u32) {
        let Some(seat) = &self.seat else { return };
        if let Some(edge) = self.edge(self.at) {
            self.toplevel.resize(seat, serial, edge);
            return;
        }
        if self.app.press() == Reply::Move {
            let now = Instant::now();
            if self
                .clicked
                .is_some_and(|before| now.duration_since(before) < DOUBLE)
            {
                self.clicked = None;
                if self.maximized {
                    self.toplevel.unset_maximized();
                } else {
                    self.toplevel.set_maximized();
                }
            } else {
                self.held = Some((serial, self.at));
                self.clicked = Some(now);
            }
        }
    }

    fn pointer_shape(&mut self) {
        let (Some(shapes), true) = (&self.shapes, self.at.0 > -GRAB_OUT * 2.0) else {
            return;
        };
        let shape = match self.edge(self.at) {
            Some(ResizeEdge::Top | ResizeEdge::Bottom) => Shape::NsResize,
            Some(ResizeEdge::Left | ResizeEdge::Right) => Shape::EwResize,
            Some(ResizeEdge::TopLeft | ResizeEdge::BottomRight) => Shape::NwseResize,
            Some(ResizeEdge::TopRight | ResizeEdge::BottomLeft) => Shape::NeswResize,
            _ => match self.app.cursor() {
                Cursor::Arrow => Shape::Default,
                Cursor::Hand => Shape::Pointer,
                Cursor::Grab => Shape::Grab,
                Cursor::Text => Shape::Text,
                Cursor::Grabbing => Shape::Grabbing,
            },
        };
        if self.shape != Some(shape) {
            shapes.set_shape(self.entered, shape);
            self.shape = Some(shape);
        }
    }

    fn done(&mut self, ask: Reply) {
        self.done |= ask == Reply::Close;
    }

    // ------------------------------------------------------------ keys

    fn key(&mut self, code: u32) {
        let Some(key) = keymap::key(code, self.mods.shift, &self.letters) else {
            return;
        };
        let ask = self.app.key(key, self.mods);
        if ask == Reply::Paste {
            self.paste();
        }
        self.done(ask);
        self.pointer_shape();
    }

    /// Asks for what the clipboard has. It comes through a pipe, and nobody
    /// waits for it here.
    fn paste(&mut self) {
        let Some(offer) = &self.clipboard else { return };
        let has = |kind: &str| {
            let mut mine = self.offers.iter().filter(|o| o.0 == offer.id());
            mine.any(|o| o.1 == kind)
        };
        let Some(kind) = TEXT.into_iter().find(|kind| has(kind)) else {
            return;
        };
        let mut ends = [-1; 2];
        // SAFETY: room for the two ends that it gives.
        if unsafe { libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) } != 0 {
            return;
        }
        // SAFETY: they were just opened, and nobody else has them.
        let [read, write] = ends.map(|fd| unsafe { OwnedFd::from_raw_fd(fd) });
        offer.receive(kind.to_owned(), write.as_fd());
        self.pasting = Some((File::from(read), Vec::new()));
    }

    /// Some of what is being pasted is here.
    fn pasted(&mut self) {
        let Some((from, text)) = &mut self.pasting else {
            return;
        };
        let mut some = [0; PASTE];
        match from.read(&mut some) {
            Ok(count) if count > 0 && text.len() < PASTE => text.extend(&some[..count]),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            // All of it, or more than anybody would write.
            _ => {
                let text = String::from_utf8_lossy(text).into_owned();
                self.pasting = None;
                self.app.paste(&text);
            }
        }
    }

    /// A key that is still down says it again.
    fn again(&mut self) {
        if let Some((code, when)) = self.repeat
            && Instant::now() >= when
        {
            self.key(code);
            self.repeat = Some((code, Instant::now() + self.rate.0));
        }
    }
}

// ---------------------------------------------------------------- events

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Window {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Window {
    fn event(
        _: &mut Self,
        shell: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            shell.pong(serial);
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for Window {
    fn event(
        window: &mut Self,
        _: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            window.configure(serial);
        }
    }
}

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for Window {
    fn event(
        window: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        event: xdg_toplevel::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_toplevel::Event::Configure {
                width,
                height,
                states,
            } => {
                let states = states
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter_map(|b| u32::from_ne_bytes(*b).try_into().ok())
                    .collect();
                window.asked = ((width, height), states);
            }
            xdg_toplevel::Event::ConfigureBounds { width, height } => {
                window.bounds = (width, height);
            }
            xdg_toplevel::Event::Close => window.done = true,
            _ => {}
        }
    }
}

impl Dispatch<wl_surface::WlSurface, ()> for Window {
    fn event(
        window: &mut Self,
        _: &wl_surface::WlSurface,
        event: wl_surface::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_surface::Event::PreferredBufferScale { factor } = event
            && window.viewport.is_none()
        {
            window.rescale(factor.max(1) as u32 * 120);
        }
    }
}

impl Dispatch<wp_fractional_scale_v1::WpFractionalScaleV1, ()> for Window {
    fn event(
        window: &mut Self,
        _: &wp_fractional_scale_v1::WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            window.rescale(scale);
        }
    }
}

impl Dispatch<wl_buffer::WlBuffer, ()> for Window {
    fn event(
        window: &mut Self,
        buffer: &wl_buffer::WlBuffer,
        event: wl_buffer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            window.released(&buffer.id());
        }
    }
}

impl Dispatch<wl_callback::WlCallback, ()> for Window {
    fn event(
        window: &mut Self,
        _: &wl_callback::WlCallback,
        event: wl_callback::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event {
            window.waiting = false;
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for Window {
    fn event(
        window: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        (): &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(has),
        } = event
        else {
            return;
        };
        if has.contains(wl_seat::Capability::Pointer) && window.pointer.is_none() {
            let pointer = seat.get_pointer(qh, ());
            let cursors = window.optional.cursors.as_ref();
            window.shapes = cursors.map(|c| c.get_pointer(&pointer, qh, ()));
            window.pointer = Some(pointer);
        }
        if has.contains(wl_seat::Capability::Keyboard) && window.keyboard.is_none() {
            window.keyboard = Some(seat.get_keyboard(qh, ()));
            let manager = window.optional.data.as_ref();
            window.data = manager.map(|m| m.get_data_device(seat, qh, ()));
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for Window {
    fn event(
        window: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use wl_pointer::{Axis, ButtonState, Event};
        match event {
            Event::Enter {
                serial,
                surface_x,
                surface_y,
                ..
            } => {
                (window.entered, window.shape) = (serial, None);
                window.moved(surface_x, surface_y);
            }
            Event::Leave { .. } => {
                window.app.leave();
                window.held = None;
                window.at = (f32::MIN, f32::MIN);
            }
            Event::Motion {
                surface_x,
                surface_y,
                ..
            } => window.moved(surface_x, surface_y),
            Event::Button {
                serial,
                button,
                state: WEnum::Value(state),
                ..
            } => match (button, state) {
                (LEFT, ButtonState::Pressed) => window.pressed(serial),
                (LEFT, _) => {
                    window.held = None;
                    let ask = window.app.release();
                    window.done(ask);
                    window.pointer_shape();
                }
                (RIGHT, ButtonState::Pressed) => {
                    // Over the header, the window's own menu.
                    if let (Some(seat), true) = (&window.seat, window.app.on_header()) {
                        let (x, y) = (window.at.0 as i32, window.at.1 as i32);
                        window.toplevel.show_window_menu(seat, serial, x, y);
                    }
                }
                _ => {}
            },
            Event::Axis {
                axis: WEnum::Value(Axis::VerticalScroll),
                value,
                ..
            } => window.wheel += value as f32,
            Event::AxisDiscrete {
                axis: WEnum::Value(Axis::VerticalScroll),
                discrete,
            } => window.notches += discrete as f32,
            Event::AxisValue120 {
                axis: WEnum::Value(Axis::VerticalScroll),
                value120,
            } => window.notches += value120 as f32 / 120.0,
            Event::Frame => {
                // A wheel says both: its notches are the ones that count.
                let by = if window.notches != 0.0 {
                    window.notches * NOTCH
                } else {
                    window.wheel
                };
                (window.wheel, window.notches) = (0.0, 0.0);
                if by != 0.0 {
                    window.app.wheel(by);
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for Window {
    fn event(
        window: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use wl_keyboard::{Event, KeyState, KeymapFormat};
        match event {
            Event::Keymap {
                format: WEnum::Value(KeymapFormat::XkbV1),
                fd,
                size,
            } => {
                let mut options = MmapOptions::new();
                options.len(size as usize);
                // SAFETY: a private copy of what the compositor gives, which
                // does not change it.
                if let Ok(map) = unsafe { options.map_copy_read_only(&fd) } {
                    window.letters = keymap::Letters::of_keymap(&String::from_utf8_lossy(&map));
                }
            }
            Event::Key {
                key,
                state: WEnum::Value(state),
                ..
            } => {
                if state == KeyState::Pressed {
                    window.repeat = (!window.rate.0.is_zero())
                        .then(|| (key, Instant::now() + window.rate.1))
                        .filter(|_| keymap::repeats(key));
                    window.key(key);
                } else if window.repeat.is_some_and(|r| r.0 == key) {
                    window.repeat = None;
                }
            }
            Event::Modifiers {
                mods_depressed,
                mods_latched,
                ..
            } => {
                let on = mods_depressed | mods_latched;
                window.mods = Mods {
                    shift: on & 1 != 0,
                    ctrl: on & 4 != 0,
                    alt: on & 8 != 0,
                };
            }
            Event::RepeatInfo { rate, delay } => {
                let every = if rate > 0 { 1000 / rate as u64 } else { 0 };
                window.rate = (
                    Duration::from_millis(every),
                    Duration::from_millis(delay.max(0) as u64),
                );
            }
            Event::Leave { .. } => {
                window.repeat = None;
                window.mods = Mods::default();
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_data_device::WlDataDevice, ()> for Window {
    fn event(
        window: &mut Self,
        _: &wl_data_device::WlDataDevice,
        event: wl_data_device::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_data_device::Event::Selection { id } = event {
            let old = std::mem::replace(&mut window.clipboard, id);
            if let Some(old) = old {
                window.offers.retain(|o| o.0 != old.id());
                old.destroy();
            }
        }
    }

    event_created_child!(Window, wl_data_device::WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (wl_data_offer::WlDataOffer, ()),
    ]);
}

impl Dispatch<wl_data_offer::WlDataOffer, ()> for Window {
    fn event(
        window: &mut Self,
        offer: &wl_data_offer::WlDataOffer,
        event: wl_data_offer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_data_offer::Event::Offer { mime_type } = event {
            window.offers.push((offer.id(), mime_type));
        }
    }
}

delegate_noop!(Window: ignore wl_data_device_manager::WlDataDeviceManager);
delegate_noop!(Window: ignore wl_compositor::WlCompositor);
delegate_noop!(Window: ignore wl_region::WlRegion);
delegate_noop!(Window: ignore wl_shm::WlShm);
delegate_noop!(Window: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Window: ignore wp_viewporter::WpViewporter);
delegate_noop!(Window: ignore wp_viewport::WpViewport);
delegate_noop!(Window: ignore wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1);
delegate_noop!(Window: ignore wp_cursor_shape_manager_v1::WpCursorShapeManagerV1);
delegate_noop!(Window: ignore wp_cursor_shape_device_v1::WpCursorShapeDeviceV1);
delegate_noop!(Window: ignore zxdg_decoration_manager_v1::ZxdgDecorationManagerV1);
delegate_noop!(Window: ignore zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1);
delegate_noop!(Window: ignore xdg_activation_v1::XdgActivationV1);
