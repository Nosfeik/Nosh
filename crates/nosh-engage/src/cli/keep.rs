//! `nosh log keep nmap -sV 10.10.10.5`: runs what you wrote as if nosh was not
//! there, and keeps what it writes beside its entry in the log. With something
//! coming in (`wl-paste | nosh log keep`), that is the output of the last one.

use super::log::output_place;
use super::{Desk, Done, usage};
use crate::folder::private;
use crate::log;
use crate::redact;
use crate::say::say;
use crate::time::Stamp;
use nosh_config::section::Secrets;
use nosh_core::Shell;
use nosh_core::disk::Disk;
use std::fs::File;
use std::io::{self, IsTerminal, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

pub fn run(desk: &Desk, args: &[&str]) -> Done {
    let args = args.strip_prefix(&["--"]).unwrap_or(args);
    let folder = desk.folder.of(desk.engaged()?);
    let Some((program, rest)) = args.split_first() else {
        return paste(&folder);
    };
    // The shell said which entry it is, and its start is on its way.
    let entry = std::env::var("NOSH_LOG_RUN").ok();
    let id = entry.as_deref().and_then(|run| {
        let (started, shell) = run.split_once('/')?;
        let started = Stamp::epoch(started)?;
        (0..40).find_map(|_| {
            let found = log::find(&folder, started, shell);
            if found.is_none() {
                std::thread::sleep(Duration::from_millis(5));
            }
            found
        })
    });
    let file = match id {
        Some(id) => {
            let path = output_place(&folder, id)?;
            let open = private().create(true).truncate(true).open(&path);
            Some(open.map_err(|e| e.to_string())?)
        }
        // The log is off: it runs all the same.
        None => {
            eprintln!(
                "nosh: {}",
                say("la bitácora está apagada", "the log is off")
            );
            None
        }
    };
    let mut command = Command::new(program);
    command
        .args(rest)
        .env_remove("NOSH_LOG_RUN")
        .env_remove("NOSH_RUNTIME_DIR")
        .env_remove("NOSH_COLORS")
        .env_remove("NOSH_BACKGROUND");
    let mut keeper = Keeper::new(file, secrets(desk, args));
    let status = if io::stdout().is_terminal() && io::stdin().is_terminal() {
        in_terminal(command, &mut keeper)
    } else {
        in_pipe(command, &mut keeper)
    };
    keeper.end();
    match status {
        Ok(status) => std::process::exit(status),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            eprintln!("nosh: {program}: {}", say("no existe", "command not found"));
            std::process::exit(127)
        }
        Err(error) => Err(format!("{program}: {error}")),
    }
}

/// What of the command line is a secret: many tools write it back.
fn secrets(desk: &Desk, args: &[&str]) -> Vec<Vec<u8>> {
    if desk.settings.secrets == Secrets::Keep {
        return Vec::new();
    }
    let quoted: Vec<String> = args
        .iter()
        .map(|a| format!("'{}'", a.replace('\'', "'\\''")))
        .collect();
    let shell = Shell {
        cwd: std::env::current_dir().unwrap_or_default(),
        home: std::env::var_os("HOME").unwrap_or_default().into(),
        ..Shell::default()
    };
    let line = quoted.join(" ");
    crate::line::secrets(&line, &[], &shell, &Disk::default(), &desk.settings)
        .into_iter()
        .map(|s: redact::Secret| s.value.into_bytes())
        // Two letters would be everywhere.
        .filter(|v| v.len() >= 4)
        .collect()
}

fn paste(folder: &Path) -> Done {
    if io::stdin().is_terminal() {
        return Err(usage("log keep COMMAND"));
    }
    let id = log::read(folder)
        .into_iter()
        // Not the one that is bringing it.
        .rfind(|e| e.took.is_some())
        .map(|e| e.id);
    let id = id.ok_or_else(|| say("la bitácora está vacía", "the log is empty").to_owned())?;
    let path = output_place(folder, id)?;
    let mut file = private()
        .create(true)
        .truncate(true)
        .open(&path)
        .map_err(|e| e.to_string())?;
    io::copy(&mut io::stdin().lock(), &mut file).map_err(|e| e.to_string())?;
    Ok(())
}

/// Writes what goes by, with the secrets taken out.
struct Keeper {
    file: Option<File>,
    secrets: Vec<Vec<u8>>,
    /// The end of what came last, which can be the start of a secret.
    held: Vec<u8>,
}

impl Keeper {
    fn new(file: Option<File>, mut secrets: Vec<Vec<u8>>) -> Self {
        secrets.sort_by_key(|s| std::cmp::Reverse(s.len()));
        Self {
            file,
            secrets,
            held: Vec::new(),
        }
    }

    fn take(&mut self, bytes: &[u8]) {
        self.held.extend_from_slice(bytes);
        self.flush(false);
    }

    fn end(&mut self) {
        self.flush(true);
    }

    fn flush(&mut self, all: bool) {
        let Some(file) = &mut self.file else {
            self.held.clear();
            return;
        };
        let mut out = Vec::with_capacity(self.held.len());
        let mut at = 0;
        while at < self.held.len() {
            let rest = &self.held[at..];
            let longer = |s: &Vec<u8>| s.len() > rest.len() && s.starts_with(rest);
            if !all && self.secrets.iter().any(longer) {
                break;
            }
            if let Some(secret) = self.secrets.iter().find(|s| rest.starts_with(s)) {
                out.extend_from_slice(b"$NOSH_SECRET");
                at += secret.len();
            } else {
                out.push(rest[0]);
                at += 1;
            }
        }
        self.held.drain(..at);
        let _ = file.write_all(&out);
    }
}

fn in_pipe(mut command: Command, keeper: &mut Keeper) -> io::Result<i32> {
    // Both outputs to one place, in the order they were written.
    let (reader, writer) = io::pipe()?;
    let mut child = command.stdout(writer.try_clone()?).stderr(writer).spawn()?;
    drop(command);
    let mut reader = reader;
    let mut chunk = [0u8; 16 * 1024];
    let mut out = io::stdout();
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => {
                keeper.take(&chunk[..read]);
                if out
                    .write_all(&chunk[..read])
                    .and_then(|()| out.flush())
                    .is_err()
                {
                    break;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    drop(reader);
    end(&mut child)
}

fn end(child: &mut Child) -> io::Result<i32> {
    let status = child.wait()?;
    Ok(status
        .code()
        .or_else(|| status.signal().map(|s| 128 + s))
        .unwrap_or(1))
}

/// In a terminal of its own, so that it has its colors and its keys: what is
/// typed goes in, and what it writes comes out.
fn in_terminal(mut command: Command, keeper: &mut Keeper) -> io::Result<i32> {
    let size = size(1);
    let (master, slave) = terminal(&size)?;
    command
        .stdin(Stdio::from(slave.try_clone()?))
        .stdout(Stdio::from(slave.try_clone()?))
        .stderr(Stdio::from(slave));
    // SAFETY: only system calls that are safe between fork and exec.
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            libc::ioctl(0, libc::TIOCSCTTY, 0);
            Ok(())
        });
    }
    let raw = Raw::enter();
    let mut child = command.spawn()?;
    // Our copies of its terminal: with them open, its end would not be seen.
    drop(command);
    let mut last = size;
    let mut typing = true;
    let mut chunk = vec![0u8; 64 * 1024];
    let mut master = File::from(master);
    let mut out = io::stdout();
    loop {
        let mut polls = [poll(master.as_raw_fd()), poll(if typing { 0 } else { -1 })];
        // SAFETY: two valid pollfds, and the count says two.
        unsafe { libc::poll(polls.as_mut_ptr(), 2, 200) };
        if polls[0].revents != 0 {
            match master.read(&mut chunk) {
                Ok(read) if read > 0 => {
                    keeper.take(&chunk[..read]);
                    let _ = out.write_all(&chunk[..read]).and_then(|()| out.flush());
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                _ => break,
            }
        }
        if polls[1].revents != 0 {
            match io::stdin().lock().read(&mut chunk) {
                Ok(read) if read > 0 => master.write_all(&chunk[..read])?,
                _ => typing = false,
            }
        }
        // The window may have changed.
        let now = self::size(1);
        if (now.ws_row, now.ws_col) != (last.ws_row, last.ws_col) {
            // SAFETY: a winsize that lives through the call.
            unsafe { libc::ioctl(master.as_raw_fd(), libc::TIOCSWINSZ, &raw const now) };
            last = now;
        }
    }
    drop(raw);
    end(&mut child)
}

fn poll(fd: RawFd) -> libc::pollfd {
    libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    }
}

fn size(fd: RawFd) -> libc::winsize {
    // SAFETY: all zeros is a valid winsize, and the pointer is to it.
    unsafe {
        let mut size: libc::winsize = std::mem::zeroed();
        libc::ioctl(fd, libc::TIOCGWINSZ, &raw mut size);
        size
    }
}

fn terminal(size: &libc::winsize) -> io::Result<(OwnedFd, OwnedFd)> {
    let (mut master, mut slave) = (0, 0);
    // SAFETY: every pointer is to something alive, or null where allowed; both
    // descriptors were just opened and nobody else owns them.
    unsafe {
        let made = libc::openpty(
            &raw mut master,
            &raw mut slave,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::from_ref(size),
        );
        if made != 0 {
            return Err(io::Error::last_os_error());
        }
        libc::fcntl(master, libc::F_SETFD, libc::FD_CLOEXEC);
        libc::fcntl(slave, libc::F_SETFD, libc::FD_CLOEXEC);
        Ok((OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave)))
    }
}

/// The terminal gives each key as it comes, until this goes away.
struct Raw(libc::termios);

impl Raw {
    fn enter() -> Option<Self> {
        // SAFETY: `before` is only used once `tcgetattr` has filled it.
        unsafe {
            let mut before: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(0, &raw mut before) != 0 {
                return None;
            }
            let mut raw = before;
            libc::cfmakeraw(&raw mut raw);
            libc::tcsetattr(0, libc::TCSADRAIN, &raw const raw);
            Some(Self(before))
        }
    }
}

impl Drop for Raw {
    fn drop(&mut self) {
        // SAFETY: the state is the one the terminal had.
        unsafe { libc::tcsetattr(0, libc::TCSADRAIN, &raw const self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_that_comes_in_two_halves() {
        let path = std::env::temp_dir().join(format!("nosh-keep-{}", std::process::id()));
        let file = File::create(&path).unwrap();
        let secrets = vec![b"Verano2026!".to_vec(), b"Verano".to_vec()];
        let mut keeper = Keeper::new(Some(file), secrets);
        for piece in ["[+] corp\\ana:Ver", "ano20", "26! (Pwn3d!) Verano", " Ver"] {
            keeper.take(piece.as_bytes());
        }
        keeper.end();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[+] corp\\ana:$NOSH_SECRET (Pwn3d!) $NOSH_SECRET Ver"
        );
        std::fs::remove_file(&path).unwrap();
    }
}
