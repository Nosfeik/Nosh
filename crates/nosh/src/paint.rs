//! `nosh paint LINE`: a line with its colors, without a shell. With `-k`, the
//! kinds instead.

use nosh_config::section::look;
use nosh_config::{Config, Depth, Mode, Theme};
use nosh_core::{Session, Shell};
use nosh_highlight::{ShellWorld, paint};
use nosh_line::Options;
use nosh_spec::Specs;
use std::process::{Command, ExitCode};

pub fn cli(args: &[String]) -> ExitCode {
    let mut kinds = false;
    let mut look = look::Look::default();
    let mut line = None;
    for arg in args {
        match arg.as_str() {
            "-k" => kinds = true,
            "--dark" => look.theme = Some(Mode::Dark),
            "--light" => look.theme = Some(Mode::Light),
            "--ansi" => look.theme = Some(Mode::Ansi),
            _ => line = Some(arg.as_str()),
        }
    }
    let Some(line) = line else {
        return ExitCode::from(2);
    };
    let var = |name: &str| std::env::var(name).unwrap_or_default();
    let mut shell = Shell {
        cwd: std::env::current_dir().unwrap_or_default(),
        home: var("HOME").into(),
        ..Shell::default()
    };
    shell.apply(&[b"path".to_vec(), var("PATH").into_bytes()]);
    // Only zsh knows its builtins.
    if let Ok(output) = Command::new("zsh")
        .args(["-fc", "print -rl -- ${(k)builtins}"])
        .output()
    {
        let names = String::from_utf8_lossy(&output.stdout);
        shell.builtins = names.lines().map(str::to_owned).collect();
    }
    let session = Session::offline(shell);
    let shell = session.shell();
    let script = nosh_line::parse(line, Options::default());
    let world = ShellWorld::new(&shell, &session.shared, |_| None);
    let painted = paint(line, usize::MAX, &script, &world, &Specs);
    let config = Config {
        look,
        ..Config::default()
    };
    let theme = Theme::new(&config, Mode::Dark, Depth::True);
    let mut at = 0;
    let mut out = String::new();
    for region in painted.regions {
        let text = region.span.of(line);
        if kinds {
            println!("{}\t{text}", region.kind);
            continue;
        }
        out.push_str(line.get(at..region.span.start).unwrap_or_default());
        out.push_str(&format!("{}{text}\x1b[0m", theme.sgr(region.kind)));
        at = region.span.end;
    }
    if !kinds {
        println!("{out}{}", line.get(at..).unwrap_or_default());
    }
    ExitCode::SUCCESS
}
