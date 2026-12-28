//! Answers that come at any moment: late, many together, of a folder one has
//! left, with a list or a picker open, in the middle of a line, of a paste or
//! of a change of size. What is written never moves, and nothing is drawn over
//! something else.

use nosh_lab::{Home, Shell, keys};
use std::time::Duration;

/// Ctrl+O calls up a storm: for a second and a half, every few thousandths, a
/// better answer for the prompt on the screen (its left side is of another
/// width each time, and its right side is a number) and one for the prompt
/// before it.
const STORM: &str = r#"
_storm() {
  local n
  IFS= read -r -u $1 n || { zle -F $1; exec {1}<&-; typeset -g storm=over; return 0 }
  _nosh_on_prompt $(( _nosh_p_id - 1 )) "OLD ❯ " 6 '' '' 1 '' "$_nosh_p_rest" "$_nosh_p_wants" "$_nosh_p_waits" 3 OLD
  local left=L${(l:n % 7::x:)} below=
  [[ -n $_nosh_p_below ]] && below="under$n"
  _nosh_on_prompt $_nosh_p_id "$left ❯ " $(( $#left + 3 )) "❯ " "$below" 1 '' "$_nosh_p_rest" "$_nosh_p_wants" "$_nosh_p_waits" 4 R$(( 100 + n ))
}
_storm_start() {
  local fd
  exec {fd}< <(for n in {1..300}; do print $n; sleep 0.005; done)
  zle -F -w $fd _storm
}
zle -N _storm
zle -N _storm_start
bindkey '^O' _storm_start
"#;

fn start(layout: &str) -> Option<(Home, Shell)> {
    let mut home = Home::plain().unwrap();
    home.write(
        ".config/nosh/config.toml",
        &format!("layout = \"{layout}\"\n"),
    )
    .unwrap();
    for name in ["uno", "dos", "tres"] {
        home.write(&format!("olmeca/{name}.txt"), "x\n").unwrap();
    }
    home.write(
        ".zshrc",
        &format!("bindkey -e\nautoload -U compinit && compinit\nzstyle ':completion:*' menu select\nsource $NOSH_LAB_PLUGIN\n{STORM}cd ~/olmeca\n"),
    )
    .unwrap();
    home.set("NOSH_PROMPT", "1");
    home.real(&["sleep"]).unwrap();
    let zsh = std::process::Command::new("zsh").arg("--version").output();
    if zsh.is_err() || nosh_lab::binary().is_none() {
        return None;
    }
    let mut shell = Shell::sized(&home, 24, 80).unwrap();
    shell.until(5, |s| s.text().contains("olmeca"));
    shell.quiet(Duration::from_millis(300));
    Some((home, shell))
}

/// The row where the command is written.
fn row(shell: &Shell) -> String {
    let screen = shell.screen();
    let at = usize::from(screen.cursor_position().0);
    screen.rows(0, screen.size().1).nth(at).unwrap_or_default()
}

/// Reads for a while and looks at each screen there is.
fn watch(shell: &mut Shell, time: u64, mut look: impl FnMut(&Shell)) {
    let end = std::time::Instant::now() + Duration::from_millis(time);
    while std::time::Instant::now() < end {
        // What is between the two marks a terminal shows when it is all there.
        let shown = |s: &Shell| count(s, b"\x1b[?2026h") == count(s, b"\x1b[?2026l");
        if shell.read(Duration::from_millis(3)) && shown(shell) {
            look(shell);
        }
    }
}

fn count(shell: &Shell, what: &[u8]) -> usize {
    shell.raw.windows(what.len()).filter(|w| *w == what).count()
}

fn never_old(shell: &Shell) {
    assert!(!shell.text().contains("OLD"), "{}", shell.text());
}

#[test]
fn a_line_being_written() {
    for layout in ["classic", "below"] {
        let Some((_home, mut shell)) = start(layout) else {
            return;
        };
        shell.send(b"\x0f");
        // Without anything written it is what was said last.
        let mut widths = std::collections::BTreeSet::new();
        watch(&mut shell, 200, |s| {
            never_old(s);
            widths.insert(row(s).find('❯'));
        });
        assert!(widths.len() > 3, "{layout}: {widths:?}");
        shell.send(b"e");
        shell.until(2, |s| row(s).contains("❯ e"));
        let place = row(&shell).find("❯ e").unwrap();
        let mut typed = String::from("e");
        for key in "cho uno dos".chars() {
            shell.send(key.to_string().as_bytes());
            typed.push(key);
            shell.until(2, |s| {
                let left = row(s).chars().take_while(|c| *c != '❯').count() + 2;
                usize::from(s.screen().cursor_position().1) == left + typed.len()
            });
            watch(&mut shell, 20, |s| {
                never_old(s);
                let row = row(s);
                assert_eq!(
                    row.find(&format!("❯ {}", typed.trim_end())),
                    Some(place),
                    "{layout}: {row}"
                );
                let column = usize::from(s.screen().cursor_position().1);
                let left = row[..place].chars().count() + 2;
                assert_eq!(column, left + typed.len(), "{layout}: {row}");
            });
        }
        // In the middle of it too.
        for _ in 0..4 {
            shell.send(b"\x1b[D");
        }
        watch(&mut shell, 60, never_old);
        shell.send(b"X");
        shell.until(2, |s| row(s).contains("unoX dos"));
        watch(&mut shell, 60, |s| {
            assert_eq!(
                row(s).find("❯ echo unoX dos"),
                Some(place),
                "{layout}: {}",
                row(s)
            );
        });
        // The right side is what was said last, and there is only one.
        shell.until(5, |s| row(s).trim_end().ends_with("R400"));
        assert!(
            row(&shell).trim_end().ends_with("R400"),
            "{layout}: {}",
            row(&shell)
        );
        assert_eq!(shell.text().matches("❯").count(), 1, "{}", shell.text());
        // Empty again: now it can move.
        shell.send(b"\x05\x15");
        shell.until(2, |s| row(s).starts_with("Lxxxxxx ❯ "));
        assert!(
            row(&shell).starts_with("Lxxxxxx ❯ "),
            "{layout}: {}",
            row(&shell)
        );
    }
}

#[test]
fn a_list_and_a_picker() {
    let Some((_home, mut shell)) = start("classic") else {
        return;
    };
    let names = |text: &str| {
        ["uno.txt", "dos.txt", "tres.txt"]
            .iter()
            .all(|n| text.contains(n))
    };
    shell.type_text("command cat ");
    shell.send(b"\x0f");
    watch(&mut shell, 30, never_old);
    // While one chooses, the answers wait.
    shell.send(b"\t");
    shell.until(5, |s| s.text().contains("tres.txt"));
    shell.quiet(Duration::from_millis(5));
    let mut seen = 0;
    watch(&mut shell, 300, |s| {
        never_old(s);
        seen += 1;
        assert!(names(&s.text()), "{}", s.text());
    });
    let after = shell.text();
    assert!(names(&after), "{after}");
    shell.send(b"\x07");
    shell.until(5, |s| !s.text().contains("tres.txt"));

    // The picker has the screen for itself.
    shell.send(b"\x15\x0f");
    shell.settle();
    shell.send(&keys("^T"));
    shell.until(5, |s| s.text().contains("tres.txt"));
    watch(&mut shell, 300, |s| {
        never_old(s);
        let text = s.text();
        assert!(
            text.matches("R1").count() + text.matches("R2").count() <= 1,
            "{text}"
        );
    });
    shell.send(b"\x1b");
    shell.until(5, |s| !s.text().contains("tres.txt"));
    shell.until(5, |s| row(s).trim_end().ends_with("R400"));
    assert_eq!(shell.text().matches("R400").count(), 1, "{}", shell.text());
}

/// The colors go off right when the window changes its size: in a trap the line
/// can only be read, and what was painted is taken away with the next key.
#[test]
fn without_colors_in_the_middle_of_a_new_size() {
    let Some((_home, mut shell)) = start("classic") else {
        return;
    };
    shell.run("TRAPWINCH() { NOSH_HIGHLIGHT=0; _nosh_hl_switch }");
    shell.run("left() { zle -M \"left=${#${(M)region_highlight:#*memo=nosh*}}\" }; zle -N left; bindkey '^O' left");
    shell.send(b"echo corto");
    shell.until(2, |s| row(s).contains("❯ echo corto"));
    shell.quiet(Duration::from_millis(200));
    shell.send(b"\x0f");
    let some = |s: &Shell| s.text().contains("left=") && !s.text().contains("left=0");
    assert!(shell.until(2, some), "{}", shell.text());
    shell.resize(24, 100);
    shell.quiet(Duration::from_millis(200));
    assert!(!shell.text().contains("read-only"), "{}", shell.text());
    shell.send(b"s");
    shell.until(2, |s| row(s).contains("❯ echo cortos"));
    assert_eq!(shell.text().matches("echo corto").count(), 1);
    shell.send(b"\x0f");
    let none = |s: &Shell| s.text().contains("left=0");
    assert!(shell.until(2, none), "{}", shell.text());
}

#[test]
fn a_paste_a_new_size_and_another_folder() {
    let Some((_home, mut shell)) = start("classic") else {
        return;
    };
    shell.send(b"\x0f");
    watch(&mut shell, 50, never_old);
    let long = "echo ".to_owned() + &"0123456789".repeat(12) + " fin";
    shell.send(format!("\x1b[200~{long}\x1b[201~").as_bytes());
    // In two rows: nothing of it is lost or written twice.
    let flat = |s: &Shell| s.text().replace('\n', "");
    shell.until(2, |s| flat(s).contains(&long));
    watch(&mut shell, 150, |s| {
        assert!(flat(s).contains(&long), "{}", s.text())
    });
    shell.send(b"\x15echo corto");
    shell.until(2, |s| row(s).contains("❯ echo corto"));
    for columns in [60, 100, 80] {
        shell.resize(24, columns);
        shell.until(2, |s| row(s).contains("❯ echo corto"));
        watch(&mut shell, 60, never_old);
        assert!(row(&shell).contains("❯ echo corto"), "{}", shell.text());
        assert_eq!(
            shell.text().matches("echo corto").count(),
            1,
            "{}",
            shell.text()
        );
    }
    // Enter in the middle of it: what comes is for a prompt that is gone.
    shell.send(b"\x15cd ..\r");
    shell.until(2, |s| row(s).contains("~ ❯") || row(s).starts_with('L'));
    watch(&mut shell, 1500, never_old);
    let past: Vec<String> = shell.rows();
    assert!(past.iter().any(|r| r == "❯ cd .."), "{past:?}");
}
