//! The other end, for the `nosh` command itself.

use crate::server::build;
use nosh_core::{Decoder, Frame, VERSION, frame, runtime, sys};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(2);

pub struct Client {
    stream: UnixStream,
    decoder: Decoder,
    last: u64,
}

impl Client {
    pub fn connect(dir: &Path) -> io::Result<Self> {
        let stream = UnixStream::connect(runtime::socket(dir))?;
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        Ok(Self {
            stream,
            decoder: Decoder::default(),
            last: 0,
        })
    }

    /// Asks and waits for the answer, whatever else comes in between.
    pub fn ask<F: AsRef<[u8]>>(&mut self, kind: &str, fields: &[F]) -> io::Result<Frame> {
        self.last += 1;
        self.stream
            .write_all(&frame::encode(kind, self.last, fields))?;
        let mut chunk = [0u8; 16 * 1024];
        loop {
            while let Some(frame) = self
                .decoder
                .next_frame()
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?
            {
                if frame.id == self.last && frame.kind == "error" {
                    return Err(io::Error::other(frame.text(0)));
                }
                if frame.id == self.last {
                    return Ok(frame);
                }
            }
            match self.stream.read(&mut chunk)? {
                0 => return Err(io::Error::from(io::ErrorKind::UnexpectedEof)),
                read => self.decoder.push(&chunk[..read]),
            }
        }
    }

    /// The daemon's own account of itself, in pairs.
    pub fn status(&mut self) -> io::Result<Vec<(String, String)>> {
        let frame = self.ask("status", &[""; 0])?;
        Ok((0..frame.fields.len() / 2)
            .map(|i| (frame.text(i * 2), frame.text(i * 2 + 1)))
            .collect())
    }
}

/// Makes sure that the daemon runs, and that it is this very binary: one of
/// another version is told to go. Gives the path of the socket.
pub fn up(dir: &Path) -> io::Result<PathBuf> {
    if let Ok(mut client) = Client::connect(dir) {
        let status = client.status().unwrap_or_default();
        let is = |key: &str, value: &str| status.iter().any(|(k, v)| k == key && v == value);
        if is("version", VERSION) && is("build", &build()) {
            return Ok(runtime::socket(dir));
        }
        let _ = client.ask("quit", &[""; 0]);
    }
    let limit = Instant::now() + PATIENCE;
    loop {
        start(dir)?;
        // Another shell may have started one at the same time, or the old
        // one may still be holding the lock.
        if let Ok(mut client) = Client::connect(dir)
            && client.status().is_ok()
        {
            return Ok(runtime::socket(dir));
        }
        if Instant::now() > limit {
            return Err(io::Error::from(io::ErrorKind::TimedOut));
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Starts a daemon and waits until it says it is ready, or it ends.
fn start(dir: &Path) -> io::Result<()> {
    let mut command = Command::new("/proc/self/exe");
    command
        .arg0("nosh")
        .arg("daemon")
        .env("NOSH_RUNTIME_DIR", dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // SAFETY: setsid is safe to call between fork and exec.
    unsafe {
        command.pre_exec(|| {
            sys::detach();
            Ok(())
        });
    }
    let mut child = command.spawn()?;
    if let Some(out) = child.stdout.take() {
        let mut line = String::new();
        let _ = BufReader::new(out).read_line(&mut line);
        if line.is_empty() {
            // It ended: somebody else has the lock.
            let _ = child.wait();
        }
    }
    Ok(())
}

pub fn quit(dir: &Path) -> io::Result<()> {
    Client::connect(dir)?.ask("quit", &[""; 0]).map(|_| ())
}
