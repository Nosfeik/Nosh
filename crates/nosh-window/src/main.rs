//! `nosh-window [--system dark|light] [--ready]`: opens the window of
//! `nosh config`. It is that command who calls it.
//!
//! With `--ready` it writes a line once the window is on the screen; before
//! that, the end of it with an error means that there is no screen.

use nosh_config::{File, Mode, Store};
use nosh_preview::Editor;
use nosh_window::fonts::Fonts;
use nosh_window::{App, calm};
use std::io::Write;
use std::process::ExitCode;

fn main() -> ExitCode {
    match open() {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("nosh-window: {reason}");
            ExitCode::FAILURE
        }
    }
}

fn open() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let system = args
        .iter()
        .position(|a| a == "--system")
        .and_then(|at| Mode::setting(args.get(at + 1)?).flatten());
    let path = nosh_config::path().ok_or("no home")?;
    let file = File::open(&path).map_err(|p| format!("{}:{p}", path.display()))?;
    let store = Store::new(Some(path));
    let fonts = Fonts::new().ok_or("no fonts")?;
    let mut editor = Editor::new(file);
    editor.start_from(nosh_config::describe::minimal);
    let mut app = App::new(editor, store, system, fonts);
    app.animate(calm::still(), calm::ask_gnome());
    let ready = || {
        if args.iter().any(|a| a == "--ready") {
            let mut out = std::io::stdout();
            let _ = out.write_all(b"ready\n").and_then(|()| out.flush());
        }
    };
    nosh_window::open(app, ready)
}
