//! `nosh-lab try [--mine] COMMAND...`: runs commands in a shell with nosh,
//! in a temporary home, and shows what they write.
//! `nosh-lab bench [--quick] [--lines]`: the latency of a key, in a table.
//! `nosh-lab bench-pick [--quick]`: the pickers, over the files of this
//! machine.
//! `nosh-lab tab [--quick]`: the latency of a completion.
//! `nosh-lab bench-prompt [--quick] [--all] [FOLDER]...`: the time from Enter
//! to the next prompt, in a small folder and in those, against powerlevel10k.
//! With `--all`, against nosh with every piece there is, and what each costs.
//! `nosh-lab bench-start [--quick]`: a new terminal, with the prompt from the
//! first moment and without it.
//! `nosh-lab bench-day [--quick] [--all]`: a shell like yours with everything on, beside the
//! same without nosh.
//! `nosh-lab photos-prompt FOLDER`: the prompt in the situations of its
//! design, beside the drawings. Two of them need a container that is running.
//! `nosh-lab start-photos FOLDER`: a new terminal, frame by frame.
//! `nosh-lab layouts FOLDER`: the layouts and the marks of the prompt.
//! `nosh-lab shot FILE THEME SETTINGS SCENE...`: some prompts with those
//! settings, in a picture.
//! `nosh-lab photos FOLDER`: command lines with their colors, as pictures.
//! `nosh-lab lines FOLDER`: twelve lines of a working day, in each palette and
//! beside zsh-syntax-highlighting.
//! `nosh-lab colors FOLDER [NOSH]`: the lines the colors are judged with; over
//! them, those of another `nosh`.
//! `nosh-lab pickers FOLDER`: the pickers, as pictures.
//! `nosh-lab tab-photos FOLDER`: Tab and templates, as pictures.
//! `nosh-lab tools FOLDER [YOURS]`: `lsd` and `bat`, beside what nosh draws
//! of them, or before and after nosh with the settings of a folder.
//! `nosh-lab icons FOLDER [NOSH]`: the drawings of the folders of a home, in
//! the real `lsd`; beside them, those of another `nosh`.
//! `nosh-lab day FOLDER`: a shell like yours with everything on, as pictures.
//! `nosh-lab desk FOLDER`: a real kitty and the window, in a sway of its own.
//! `nosh-lab engagement FOLDER`: pictures of an engagement and its log.
//! `nosh-lab type [--mine] [-r COMMAND]... [-k KEYS]... TEXT`: runs the
//! commands, types the text, presses the keys (`^T`, `\e` for Alt or Escape)
//! and shows the screen with its colors. `NOSH_LAB_ZSHRC` is what its
//! `.zshrc` says, and `NOSH_LAB_LOCAL` goes at the end of `.zshrc.local`.

mod colors;
mod desk;
mod engagement;
mod photos;
mod photos_prompt;
mod photos_start;
mod pickers;
mod sheets;
mod tab_photos;
mod whole;

use nosh_lab::{Home, Shell};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| args.iter().any(|a| a == name);
    let folder = args.get(1).map_or(".", String::as_str);
    let result = match args.first().map(String::as_str) {
        Some("try") => attempt(&args[1..]),
        Some("type") => type_it(&args[1..]),
        Some("bench") => nosh_lab::bench::run(has("--quick"), has("--lines")),
        Some("bench-pick") => nosh_lab::bench_pick::run(if has("--quick") { 5 } else { 30 }),
        Some("bench-prompt") => {
            let folders = args.iter().skip(1).filter(|a| !a.starts_with("--"));
            let folders: Vec<String> = folders.cloned().collect();
            if has("--all") {
                nosh_lab::bench_prompt::every(has("--quick"), &folders)
            } else {
                nosh_lab::bench_prompt::run(has("--quick"), &folders)
            }
        }
        Some("bench-start") => nosh_lab::bench_start::run(if has("--quick") { 5 } else { 30 }),
        Some("bench-day") => nosh_lab::bench_whole::run(has("--quick"), has("--all")),
        Some("tab") => nosh_lab::tab::run(has("--quick")),
        Some("scene") => photos_prompt::scene(&args[1..]),
        Some("photos-prompt") => {
            photos_prompt::choices(folder).and_then(|()| photos_prompt::photos(folder))
        }
        Some("shot") => photos_prompt::shot(&args[1..]),
        Some("start-photos") => photos_start::take(folder),
        Some("layouts") => photos_prompt::choices(folder),
        Some("photos") => photos::take(folder),
        Some("lines") => sheets::take(folder),
        Some("colors") => colors::take(folder, args.get(2).map(String::as_str)),
        Some("pickers") => pickers::take(folder),
        Some("tab-photos") => tab_photos::take(folder),
        Some("engagement") => engagement::take(folder),
        Some("desk") => desk::take(folder),
        Some("day") => whole::take(folder),
        Some("tools") => nosh_lab::tools::take(folder, args.get(2).map(String::as_str)),
        Some("icons") => nosh_lab::tools::icons(folder, args.get(2).map(String::as_str)),
        _ => {
            eprintln!(
                "nosh-lab try [--mine] COMMAND... | type [--mine] [-r COMMAND]... [-k KEYS]... TEXT | bench [--quick] [--lines] | bench-pick [--quick] | bench-prompt [--quick] [--all] [FOLDER]... | bench-start [--quick] | bench-day [--quick] [--all] | tab [--quick] | photos FOLDER | photos-prompt FOLDER | start-photos FOLDER | layouts FOLDER | shot FILE THEME SETTINGS SCENE... | lines FOLDER | colors FOLDER [NOSH] | pickers FOLDER | tab-photos FOLDER | engagement FOLDER | tools FOLDER [YOURS] | icons FOLDER [NOSH] | day FOLDER | desk FOLDER"
            );
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("nosh-lab: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Its programs are stand-ins, but for the few that can do no harm.
fn home(mine: bool) -> std::io::Result<Home> {
    if mine {
        return Home::like_yours();
    }
    let home = Home::plain()?;
    home.real(nosh_lab::HARMLESS)?;
    Ok(home)
}

fn attempt(args: &[String]) -> std::io::Result<()> {
    let mine = args.first().is_some_and(|a| a == "--mine");
    let home = home(mine)?;
    let mut shell = Shell::start(&home)?;
    println!("{}", shell.text().trim_end());
    for command in args.iter().skip(usize::from(mine)) {
        println!("$ {command}\n{}", shell.run(command));
    }
    Ok(())
}

fn type_it(args: &[String]) -> std::io::Result<()> {
    let mine = args.first().is_some_and(|a| a == "--mine");
    let home = home(mine)?;
    if let Ok(zshrc) = std::env::var("NOSH_LAB_ZSHRC") {
        home.write(".zshrc", &zshrc)?;
    }
    if let Ok(more) = std::env::var("NOSH_LAB_LOCAL") {
        home.append(".zshrc.local", &more)?;
    }
    let mut shell = Shell::start(&home)?;
    let mut rest = args.iter().skip(usize::from(mine));
    while let Some(arg) = rest.next() {
        if arg == "-r" {
            if let Some(command) = rest.next() {
                shell.run(command);
            }
        } else if arg == "-k" {
            if let Some(keys) = rest.next() {
                shell.send(&nosh_lab::keys(keys));
                shell.quiet(std::time::Duration::from_millis(150));
            }
        } else {
            shell.type_text(arg);
        }
    }
    let screen = shell.screen();
    let columns = screen.size().1;
    for row in screen.rows_formatted(0, columns) {
        if !row.is_empty() {
            println!("{}\x1b[0m", String::from_utf8_lossy(&row));
        }
    }
    Ok(())
}
