//! `nosh config`: the configurator, and what scripts need of it.

use nosh_config::{File, Store};
use nosh_core::runtime;
use nosh_daemon::Client;
use nosh_preview::Editor;
use std::path::Path;
use std::process::ExitCode;

pub fn cli(args: &[String]) -> ExitCode {
    let Some(path) = nosh_config::path() else {
        return ExitCode::FAILURE;
    };
    match args.first().map(String::as_str) {
        None => edit(&path, true),
        Some("--tui" | "--tty") => edit(&path, false),
        Some("--reset") => match open(&path) {
            Some(mut editor) => {
                editor.reset_all();
                done(editor.trouble().is_none())
            }
            None => ExitCode::FAILURE,
        },
        Some("path") => {
            println!("{}", path.display());
            ExitCode::SUCCESS
        }
        // What is wrong with the file, as `file:line: key: reason`.
        Some("check") => {
            let problems = match File::open(&path) {
                Ok(file) => file.problems().to_vec(),
                Err(problem) => vec![problem],
            };
            for problem in &problems {
                println!("{}:{problem}", path.display());
            }
            done(problems.is_empty())
        }
        Some("reload") => {
            let asked =
                Client::connect(&runtime::dir()).and_then(|mut c| c.ask("config", &["reload"]));
            done(asked.is_ok())
        }
        Some(_) => {
            eprintln!("nosh config [--tui|--reset|path|check|reload]");
            ExitCode::from(2)
        }
    }
}

fn done(well: bool) -> ExitCode {
    if well {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn open(path: &Path) -> Option<Editor> {
    match File::open(path) {
        Ok(file) => Some(Editor::new(file)),
        Err(problem) => {
            eprintln!("{}:{problem}", path.display());
            None
        }
    }
}

/// The window if there is a screen, and if not the wizard in the terminal.
fn edit(path: &Path, window: bool) -> ExitCode {
    let Some(mut editor) = open(path) else {
        return ExitCode::FAILURE;
    };
    if window
        && nosh_config_window::screen()
        && nosh_config_window::open(nosh_config_wizard::background())
    {
        return ExitCode::SUCCESS;
    }
    let store = Store::new(Some(path.to_owned()));
    let well = nosh_config_wizard::ask(&mut editor, &store);
    if let Some(trouble) = editor.trouble() {
        eprintln!("{}: {}", path.display(), trouble.reason);
    }
    done(well)
}
