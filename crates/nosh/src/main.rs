//! The one binary: the daemon, and the commands around it.

mod config;
mod first;
mod paint;

use nosh_core::{Service, VERSION, runtime};
use nosh_daemon::Client;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

/// Everything the daemon can answer. A new feature adds its line here, and
/// its command in `main`.
fn services() -> Vec<Arc<dyn Service>> {
    vec![
        Arc::new(nosh_highlight::HighlightService::new(in_scope)),
        Arc::new(nosh_complete::CompleteService),
        Arc::new(nosh_pick::PickService::default()),
        Arc::new(nosh_engage::EngageService::default()),
        Arc::new(nosh_prompt::PromptService::default()),
        Arc::new(nosh_tools::Service::default()),
    ]
}

/// Whether a host is one of those of the engagement in force.
fn in_scope(host: &str) -> Option<bool> {
    match nosh_engage::current().covers(host) {
        nosh_engage::Scope::In => Some(true),
        nosh_engage::Scope::Out => Some(false),
        nosh_engage::Scope::Unknown => None,
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let (command, rest) = match args.split_first() {
        Some((command, rest)) => (command.as_str(), rest),
        None => ("", &[][..]),
    };
    match command {
        "daemon" => daemon(),
        "up" => report(nosh_daemon::up(&runtime::dir()).map(|p| println!("{}", p.display()))),
        "quit" => report(nosh_daemon::quit(&runtime::dir())),
        "restart" => {
            let _ = nosh_daemon::quit(&runtime::dir());
            report(nosh_daemon::up(&runtime::dir()).map(|_| ()))
        }
        "status" => report(status()),
        "paint" => paint::cli(rest),
        "config" => config::cli(rest),
        "complete" => nosh_complete::cli(rest),
        "tpl" => nosh_complete::templates_cli(rest),
        "pick" | "locate" => nosh_pick::cli(&args),
        "target" | "eng" | "log" | "note" | "redact" => nosh_engage::cli(&args),
        "prompt" => nosh_prompt::cli(rest),
        "--version" | "version" => {
            println!("nosh {VERSION}");
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!(
                "nosh daemon|up|quit|restart|status|config|paint|complete|tpl|pick|locate|target|eng|log|note|prompt|version"
            );
            ExitCode::from(2)
        }
    }
}

fn daemon() -> ExitCode {
    let idle = std::env::var("NOSH_IDLE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(30 * 60);
    report(nosh_daemon::run(
        nosh_daemon::Options {
            dir: runtime::dir(),
            settings: nosh_config::path(),
            idle: Duration::from_secs(idle),
        },
        services(),
    ))
}

fn status() -> std::io::Result<()> {
    for (key, value) in Client::connect(&runtime::dir())?.status()? {
        println!("{key} {value}");
    }
    Ok(())
}

fn report(result: std::io::Result<()>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("nosh: {error}");
            ExitCode::FAILURE
        }
    }
}
