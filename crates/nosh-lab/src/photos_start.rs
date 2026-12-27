//! `nosh-lab start-photos FOLDER`: a new terminal, frame by frame, with the
//! prompt from the first moment and without it, while somebody types; and a
//! prompt that gets better answers while a line is being written.

use nosh_lab::{Home, Look, Picture, Scene, Shell};
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

const LINE: &str = "source ${NOSH_LAB_PLUGIN:h}/nosh.instant.zsh\n";
const TYPED: &str = "nmap -sV $TARGET";
const COLUMNS: u16 = 76;

/// A caption, as one more screen.
fn says(text: &str) -> vt100::Screen {
    let mut parser = vt100::Parser::new(1, COLUMNS, 0);
    parser.process(format!("\x1b[2m{text}\x1b[0m").as_bytes());
    parser.screen().clone()
}

/// The screen at each of these moments, in thousandths of a second. Somebody
/// starts typing at `from`, a key every 9.
fn film(home: &Home, at: &[u64], from: u64) -> io::Result<Vec<vt100::Screen>> {
    let start = Instant::now();
    let mut shell = Shell::open(home, 3, COLUMNS)?;
    let mut keys = TYPED.bytes().zip(0..).peekable();
    let mut taken = Vec::new();
    for moment in at {
        let moment = start + Duration::from_millis(*moment);
        while Instant::now() < moment {
            shell.read(Duration::from_millis(1));
            while let Some((key, _)) =
                keys.next_if(|(_, n)| start.elapsed() >= Duration::from_millis(from + n * 9))
            {
                shell.send(&[key]);
            }
        }
        taken.push(shell.screen().clone());
    }
    Ok(taken)
}

pub fn take(folder: &str) -> io::Result<()> {
    let picture = Picture::new(30.0)?;
    let mut look = Look::DARK;
    look.cursor = 0x60_a5fa;
    let save = |frames: &[vt100::Screen], name: &str| {
        let scenes: Vec<Scene<'_>> = frames.iter().map(|screen| Scene { screen, look }).collect();
        picture.save(&scenes, &Path::new(folder).join(name))
    };

    let at = [3, 6, 40, 80, 120, 400];
    let mut frames = Vec::new();
    for line in [true, false] {
        let home = Home::like_yours()?;
        home.write(
            ".config/nosh/config.toml",
            "mark = \"logo\"\naccent = \"blue\"\nleft = [\"machine\", \"dir\", \"vpn\", \"git\"]\n",
        )?;
        home.nosh(&["eng", "new", "olmeca", "10.10.11.42"])?;
        let mut shell = Shell::sized(&home, 10, COLUMNS)?;
        for _ in 0..2 {
            shell.type_text(":");
            shell.enter();
            shell.quiet(Duration::from_millis(300));
        }
        if line {
            let zshrc = std::fs::read_to_string(home.path().join(".zshrc"))?;
            home.write(".zshrc", &format!("{LINE}{zshrc}"))?;
        }
        // The first one is for the disk.
        film(&home, &[500], 1000)?;
        frames.push(says(if line {
            "con la línea al principio del .zshrc"
        } else {
            "sin ella"
        }));
        for (moment, screen) in at.iter().zip(film(&home, &at, 10)?) {
            frames.push(says(&format!("{moment} ms")));
            frames.push(screen);
        }
    }
    save(&frames, "arranque.png")?;

    // Every other screen of a line written while the answers keep coming.
    let home = Home::plain()?;
    home.write(
        ".config/nosh/config.toml",
        "mark = \"logo\"\naccent = \"blue\"\n",
    )?;
    home.write(
        ".zshrc",
        r#"bindkey -e
source $NOSH_LAB_PLUGIN
_late() {
  local n
  IFS= read -r -u $1 n || { zle -F $1; return 0 }
  _nosh_on_prompt $_nosh_p_id "%F{#60a5fa}~/otra-carpeta-$n ❯%f " $(( 18 + $#n )) "❯ " "" 1 '' "$_nosh_p_rest" "" "" $(( 13 + $#n )) "%F{#f2b036}respuesta $n%f"
}
zle -N _late
late() { local fd; exec {fd}< <(for n in {1..9}; do print $n; sleep 0.04; done); zle -F -w $fd _late }
zle -N late
bindkey '^O' late
"#,
    )?;
    home.real(&["sleep"])?;
    let mut home = home;
    home.set("NOSH_PROMPT", "1");
    let mut shell = Shell::sized(&home, 3, COLUMNS)?;
    shell.quiet(Duration::from_millis(400));
    let mut frames = vec![
        says("respuestas que llegan mientras se escribe"),
        shell.screen().clone(),
    ];
    shell.send(b"\x0f");
    let start = Instant::now();
    for key in "nmap -sV 10.10.11.42".bytes() {
        shell.send(&[key]);
        let next = Instant::now() + Duration::from_millis(18);
        while Instant::now() < next {
            shell.read(Duration::from_millis(2));
        }
        if frames.len() < 12 && start.elapsed().as_millis() as usize / 70 >= frames.len() / 2 {
            frames.push(says(&format!("{} ms", start.elapsed().as_millis())));
            frames.push(shell.screen().clone());
        }
    }
    shell.quiet(Duration::from_millis(200));
    frames.push(says("al final"));
    frames.push(shell.screen().clone());
    shell.send(b"\x15");
    shell.settle();
    frames.push(says("con el renglón vacío otra vez"));
    frames.push(shell.screen().clone());
    save(&frames, "respuestas-tarde.png")
}
