//! `nosh config`: the configurator, and what scripts need of it.

use nosh_config::{File, Store, describe};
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
        Some("--first") => first(&path),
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
                Ok(file) => {
                    let mut all = file.problems().to_vec();
                    all.extend(nosh_prompt::piece::check(&file));
                    all
                }
                Err(problem) => vec![problem],
            };
            for problem in &problems {
                println!("{}:{problem}", path.display());
            }
            done(problems.is_empty())
        }
        // One setting, for scripts and for who is far away: the terminals that
        // are open change at once.
        Some("get") => match args {
            [_, key] => get(&path, key),
            _ => usage(),
        },
        Some("set") => match args {
            [_, key, value] => set(&path, key, value),
            _ => usage(),
        },
        Some("unset") => match args {
            [_, key] => unset(&path, key),
            _ => usage(),
        },
        // The prompt somebody had in powerlevel10k.
        Some("import") => nosh_import::cli(&args[1..], &path),
        Some("reload") => {
            let asked =
                Client::connect(&runtime::dir()).and_then(|mut c| c.ask("config", &["reload"]));
            done(asked.is_ok())
        }
        Some(_) => usage(),
    }
}

fn usage() -> ExitCode {
    eprintln!(
        "nosh config [--tui|--reset|path|check|reload|import [FILE] [--write]|get KEY|set KEY VALUE|unset KEY]"
    );
    ExitCode::from(2)
}

fn read(path: &Path) -> Option<File> {
    File::open(path)
        .map_err(|problem| eprintln!("{}:{problem}", path.display()))
        .ok()
}

fn get(path: &Path, key: &str) -> ExitCode {
    let Some(file) = read(path) else {
        return ExitCode::FAILURE;
    };
    let value = describe::get(file.config(), key);
    if let Some(value) = &value {
        println!("{value}");
    }
    done(value.is_some())
}

fn set(path: &Path, key: &str, value: &str) -> ExitCode {
    let Some(mut file) = read(path) else {
        return ExitCode::FAILURE;
    };
    let new = match describe::set(file.config(), key, value) {
        Ok(new) => new,
        Err(problem) => {
            eprintln!("{problem}");
            return ExitCode::FAILURE;
        }
    };
    file.choose(|config| *config = new);
    // The options of a piece, which only it knows.
    if let Some(problem) = nosh_prompt::piece::check(&file)
        .iter()
        .find(|p| p.key == key)
    {
        eprintln!("{}: {}", problem.key, problem.reason);
        return ExitCode::FAILURE;
    }
    save(&file)
}

fn unset(path: &Path, key: &str) -> ExitCode {
    let Some(mut file) = read(path) else {
        return ExitCode::FAILURE;
    };
    if file.unset(key) {
        save(&file)
    } else {
        ExitCode::SUCCESS
    }
}

fn save(file: &File) -> ExitCode {
    if let Err(error) = file.save() {
        eprintln!("{}: {error}", file.path().display());
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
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

/// What the first terminal without settings runs by itself: the wizard, once.
/// Whoever makes the file is the one that asks, so that of two terminals that
/// open together only one does; and with the file there, even an empty one, it
/// never asks again.
fn first(path: &Path) -> ExitCode {
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    match std::fs::File::create_new(path) {
        Ok(_) => edit(path, false),
        Err(_) => ExitCode::SUCCESS,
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
