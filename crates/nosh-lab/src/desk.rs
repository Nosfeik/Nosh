//! `nosh-lab desk FOLDER`: the same shell in a real kitty, and the real window
//! of `nosh config` beside it.
//!
//! Both are in a sway without a screen, with a folder of the session of its
//! own: nothing of it can be seen from, or reach, the desktop of whoever runs
//! this. Drawn by the processor: it is only for a few pictures.

use crate::whole;
use nosh_lab::Home;
use std::io;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const SWAY: &str = "\
output HEADLESS-1 resolution 1920x1080 position 0 0 scale 1
output * bg #0b0c0f solid_color
default_border none
gaps inner 12
for_window [app_id=\"kitty\"] floating disable
focus_follows_mouse no
";

struct Desk {
    home: Home,
    running: Vec<Child>,
}

impl Drop for Desk {
    fn drop(&mut self) {
        // The last to start goes first. Only what was started here.
        for child in self.running.iter_mut().rev() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Desk {
    fn command(&self, program: &str) -> io::Result<Command> {
        let mut command = self.home.program(program)?;
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        Ok(command)
    }

    /// What a program that ends says.
    fn ask(&self, program: &str, args: &[&str]) -> io::Result<String> {
        let mut command = self.command(program)?;
        let output = command.args(args).stdout(Stdio::piped()).output()?;
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    fn wait(&self, what: &str, check: impl Fn(&Self) -> bool) -> io::Result<()> {
        let limit = Instant::now() + Duration::from_secs(20);
        while !check(self) {
            if Instant::now() > limit {
                return Err(io::Error::other(format!("{what} did not come")));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }

    fn kitty(&self, args: &[&str]) -> io::Result<String> {
        let to = format!("unix:{}/run/kitty", self.home.path().display());
        let mut all = vec!["@", "--to", &to];
        all.extend(args);
        self.ask("kitty", &all)
    }

    fn text(&self) -> String {
        self.kitty(&["get-text"]).unwrap_or_default()
    }

    fn types(&self, text: &str) -> io::Result<()> {
        self.kitty(&["send-text", text])?;
        std::thread::sleep(Duration::from_millis(900));
        Ok(())
    }

    fn picture(&self, folder: &Path, name: &str) -> io::Result<()> {
        std::thread::sleep(Duration::from_millis(700));
        let file = std::path::absolute(folder.join(format!("{name}.png")))?;
        self.ask("grim", &[&file.to_string_lossy()]).map(|_| ())
    }
}

pub fn take(folder: &str) -> io::Result<()> {
    let folder = Path::new(folder);
    let mut home = whole::home("")?;
    home.background = None;
    // The network of the tunnel would be another for each program here.
    home.inside.clear();
    home.write("sway", SWAY)?;
    for (name, value) in [
        ("WLR_BACKENDS", "headless"),
        ("WLR_LIBINPUT_NO_DEVICES", "1"),
        ("WLR_RENDERER", "pixman"),
        ("LIBGL_ALWAYS_SOFTWARE", "1"),
        ("WAYLAND_DISPLAY", "wayland-1"),
        (
            "__EGL_VENDOR_LIBRARY_FILENAMES",
            "/usr/share/glvnd/egl_vendor.d/50_mesa.json",
        ),
    ] {
        home.set(name, value);
    }
    let mut desk = Desk {
        home,
        running: Vec::new(),
    };
    let sway = desk.home.path().join("sway");
    let mut command = desk.command("sway")?;
    command.env_remove("WAYLAND_DISPLAY").arg("-c").arg(sway);
    desk.running.push(command.spawn()?);
    let socket = |d: &Desk| d.home.path().join("run/wayland-1").exists();
    desk.wait("sway", socket)?;

    let mut command = desk.command("kitty")?;
    command.args(["--config", "NONE", "-o", "allow_remote_control=yes"]);
    command.args([
        "-o",
        "font_family=JetBrainsMono Nerd Font",
        "-o",
        "font_size=15",
    ]);
    command.args(["-o", "background=#16181d", "-o", "foreground=#dce2ec"]);
    command.args(["-o", "window_padding_width=8", "-o", "shell=/usr/bin/zsh"]);
    command.arg("--listen-on");
    command.arg(format!("unix:{}/run/kitty", desk.home.path().display()));
    desk.running.push(command.spawn()?);
    desk.wait("kitty", |d| d.text().contains('❯'))?;

    desk.types("eng new olmeca --scope 10.10.11.0/24\\r")?;
    desk.types("target set 10.10.11.42\\r")?;
    desk.types("nmap -sC -sV -p- $TARGET -oA scans/full\\r")?;
    desk.types("nxc smb $TARGET -u svc_web -p 'Verano2026!' --shares\\r")?;
    desk.types("nmap -sU --top-ports 100 10.10.11.42 10.10.12.9 -oA scans/udp")?;
    desk.picture(folder, "20-kitty-de-verdad")?;
    desk.types("\\x15hashcat -m kerbe\\t\\t")?;
    desk.picture(folder, "21-kitty-tab")?;
    desk.types("\\x07\\x15gobuster dir -u http://$TARGET -w ")?;
    desk.types("\\x1bi")?;
    desk.picture(folder, "22-kitty-wordlists")?;
    desk.types("\\x1b")?;
    desk.types("\\x15nosh config\\r")?;
    let window = |d: &Desk| {
        // Where sway listens has its process number in the name.
        let files = std::fs::read_dir(d.home.path().join("run"));
        let names = files.into_iter().flatten().flatten().map(|f| f.path());
        let socket = names
            .into_iter()
            .find(|p| p.to_string_lossy().contains("sway-ipc"));
        let socket = socket.unwrap_or_default().to_string_lossy().into_owned();
        d.ask("swaymsg", &["-s", &socket, "-t", "get_tree", "-r"])
            .is_ok_and(|tree| tree.contains("\"nosh"))
    };
    desk.wait("the window of nosh config", window)?;
    desk.picture(folder, "23-ventana-junto-a-kitty")?;
    // The file is written, and the window and the prompt are others.
    let other = "layout = \"above\"\naccent = \"teal\"\n";
    desk.home.write(".config/nosh/config.toml", other)?;
    desk.wait("the other prompt", |d| d.text().contains('\u{e0b6}'))?;
    desk.picture(folder, "24-ventana-cambia-todo")
}
