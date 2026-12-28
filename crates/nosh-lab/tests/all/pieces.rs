//! What the pieces and the shapes ask of zsh: answers that come late, a line
//! that calls for a piece, and prompts that stay whole.

use nosh_lab::{Home, Shell};
use std::process::Command;
use std::time::Duration;

fn start(settings: &str) -> Option<(Home, Shell)> {
    let mut home = Home::plain().unwrap();
    home.write(".config/nosh/config.toml", settings).unwrap();
    home.write("olmeca/.venv/pyvenv.cfg", "version = 3.13.1\n")
        .unwrap();
    let extra = "\
correct() {
  _nosh_on_prompt $_nosh_p_id 'MUCH LONGER ❯ ' 14 \"$_nosh_p_past\" '' 1 '' \\
    \"$_nosh_p_rest\" \"$_nosh_p_wants\" \"$_nosh_p_waits\"
}
zle -N correct
bindkey '^O' correct
";
    // With `glue=1`, a better answer read together with each one.
    let glue = r#"
functions -c _nosh_frames _frames
_nosh_frames() {
  emulate -L zsh -o no_multibyte
  if [[ $glue == 1 && $_nosh_want != 0 && $_nosh_in == "prompt $_nosh_want "* ]]; then
    local -a f=( 'LATER > ' 8 '> ' '' 1 '' "$_nosh_p_rest" "$_nosh_p_wants" '' )
    local each head="prompt $_nosh_want"
    for each in "${(@)f}"; do head+=" $#each"; done
    _nosh_in+=$head$'\n'${(j::)f}
  fi
  _frames
}
"#;
    home.write(
        ".zshrc",
        &format!("bindkey -e\nsource $NOSH_LAB_PLUGIN\n{extra}{glue}"),
    )
    .unwrap();
    home.set("NOSH_PROMPT", "1");
    home.real(&["sleep"]).unwrap();
    let zsh = Command::new("zsh").arg("--version").output().is_ok();
    if !zsh || nosh_lab::binary().is_none() {
        return None;
    }
    let mut shell = Shell::sized(&home, 24, 80).unwrap();
    shell.until(5, |s| s.rows().concat().contains('~'));
    shell.quiet(Duration::from_millis(300));
    Some((home, shell))
}

fn last(shell: &Shell) -> String {
    shell.rows().pop().unwrap_or_default()
}

#[track_caller]
fn says(shell: &mut Shell, right: impl Fn(&str) -> bool) {
    let there = shell.until(5, |s| right(&last(s)));
    assert!(there, "{:?}", shell.rows());
}

#[test]
fn a_slow_piece_comes_by_itself() {
    let settings = "pieces = [\"dir\", \"python\", \"took\", \"time\"]\n[piece.took]\nshow = \"always\"\ndecimals = 1\n";
    let Some((_home, mut shell)) = start(settings) else {
        return;
    };
    let hour = |row: &str| row.trim_end().as_bytes().iter().rev().nth(2) == Some(&b':');
    says(&mut shell, hour);
    assert!(!last(&shell).contains("3.13"));
    shell.type_text("VIRTUAL_ENV=~/olmeca/.venv");
    shell.enter();
    says(&mut shell, |row| {
        row.contains("\u{e73c} olmeca 3.13.1  0.0s")
    });
    // Another folder is another question, and it does not go meanwhile.
    shell.type_text("cd olmeca; sleep 0.3");
    shell.enter();
    says(&mut shell, |row| {
        row.contains("~/olmeca ❯") && row.contains("olmeca 3.13.1  0.3s")
    });
    shell.type_text("unset VIRTUAL_ENV");
    shell.enter();
    says(&mut shell, |row| !row.contains("3.13") && hour(row));
}

/// The daemon can know better at once: then both answers are read together,
/// while the shell still waits for the first.
#[test]
fn a_correction_right_behind_the_answer() {
    let Some((_home, mut shell)) = start("") else {
        return;
    };
    shell.type_text("glue=1");
    shell.enter();
    says(&mut shell, |row| row == "LATER >");
    // And when the window changes, which waits for an answer too.
    shell.resize(24, 70);
    says(&mut shell, |row| row == "LATER >");
}

#[test]
fn what_is_written_does_not_move() {
    let Some((_home, mut shell)) = start("") else {
        return;
    };
    let before = last(&shell);
    shell.type_text("echo hi");
    says(&mut shell, |row| row == format!("{before} echo hi"));
    let typed = last(&shell);
    // Something is known better, and the left side would be longer.
    shell.send(b"\x0f");
    shell.quiet(Duration::from_millis(150));
    assert_eq!(last(&shell), typed);
    // Without anything written there is nothing to push.
    shell.send(b"\x15");
    says(&mut shell, |row| row == "MUCH LONGER ❯");
}

#[test]
fn a_piece_for_a_command() {
    let settings = "pieces = [\"dir\", \"time\"]\n[piece.time]\nwith = [\"kubectl\", \"helm\"]\n";
    let Some((_home, mut shell)) = start(settings) else {
        return;
    };
    let clock = |row: &str| {
        row.contains("\u{f017}") || row.trim_end().ends_with(|c: char| c.is_ascii_digit())
    };
    shell.type_text("alias k='kubectl --context lab'");
    shell.enter();
    shell.quiet(Duration::from_millis(200));
    assert!(!clock(&last(&shell)), "{}", last(&shell));
    for (typed, there) in [
        ("echo kubectl", false),
        ("sudo kubectl get", true),
        ("k get", true),
        ("cat x | helm ls", true),
        ("kubectlx", false),
    ] {
        shell.type_text(typed);
        if there {
            says(&mut shell, clock);
        } else {
            shell.quiet(Duration::from_millis(150));
            assert!(!clock(&last(&shell)), "{typed}: {}", last(&shell));
        }
        shell.send(b"\x15");
        says(&mut shell, |row| !clock(row));
    }
}

/// The three that say what one writes: with what the window leaves in the file
/// they are in the prompt, and with only their name nobody sees them.
#[test]
fn a_text_of_ones_own() {
    let on = "pieces = [\"dir\", \"text\", \"text2\"]\n[piece.text]\nvalue = \"cliente ACME\"\n";
    let Some((_home, mut shell)) = start(on) else {
        return;
    };
    says(&mut shell, |row| row.trim_end().ends_with("cliente ACME"));
}

#[test]
fn prompts_that_stay_whole() {
    let Some((home, mut shell)) = start("keep = \"moved\"\n") else {
        return;
    };
    for command in ["cd olmeca", "echo one", "echo two"] {
        shell.type_text(command);
        shell.enter();
        shell.quiet(Duration::from_millis(150));
    }
    let rows = shell.rows();
    let has = |rows: &[String], text: &str| rows.iter().any(|r| r.contains(text));
    assert!(has(&rows, "~/olmeca ❯ echo one"), "{rows:?}");
    assert!(rows.iter().any(|r| r == "❯ echo two"), "{rows:?}");

    // With a line of its own over the command, and with one under it.
    for layout in ["islands", "below"] {
        let settings = format!("keep = \"all\"\nlayout = \"{layout}\"\n");
        home.write(".config/nosh/config.toml", &settings).unwrap();
        shell.quiet(Duration::from_millis(400));
        shell.send(b"\x0c");
        for command in ["echo three", "echo four"] {
            shell.type_text(command);
            shell.enter();
            shell.quiet(Duration::from_millis(150));
        }
        let rows = shell.rows();
        // Only the living one has its line below.
        let folders = if layout == "below" { 1 } else { 3 };
        // `rows` ends where the cursor is.
        let count = shell.text().matches("~/olmeca").count();
        assert_eq!(count, folders, "{layout}: {}", shell.text());
        assert!(has(&rows, "echo three") && has(&rows, "four"), "{rows:?}");
    }
}

#[test]
fn one_setting_from_the_command_line() {
    let Some((home, mut shell)) = start("# Mine.\nmark = \"logo\"\n") else {
        return;
    };
    let says = |shell: &mut Shell, command: &str| {
        shell.send(b"\x0c");
        shell.type_text(&format!("{command}; echo code$?"));
        shell.enter();
        shell.until(5, |s| {
            s.rows()
                .iter()
                .any(|r| r.starts_with('=') || r.contains("=0"))
        });
        shell.quiet(Duration::from_millis(300));
        let rows = shell.rows();
        let at = rows.iter().rposition(|r| r.starts_with("code")).unwrap();
        (rows[at - 1].clone(), rows[at].clone())
    };
    let file = || std::fs::read_to_string(home.path().join(".config/nosh/config.toml")).unwrap();
    assert_eq!(
        says(&mut shell, "nosh config get mark"),
        ("logo".into(), "code0".into())
    );
    says(&mut shell, "nosh config set left dir,vpn,git");
    says(&mut shell, "nosh config set piece.vpn.icon V");
    says(&mut shell, "nosh config set mark ghost");
    assert_eq!(
        file(),
        "# Mine.\nleft = [\"dir\", \"vpn\", \"git\"]\n\n[piece.vpn]\nicon = \"V\"\n"
    );
    // The one that is open has it already.
    assert!(last(&shell).starts_with("\u{f165d}"), "{:?}", shell.rows());
    let (reason, code) = says(&mut shell, "nosh config set piece.vpn.side up");
    assert_eq!(
        (reason.as_str(), code.as_str()),
        ("piece.vpn.side: valor inválido", "code1")
    );
    let (reason, _) = says(&mut shell, "nosh config set piece.vpn.plaid 1");
    assert_eq!(reason, "piece.vpn.plaid: la pieza no tiene esta opción");
    says(&mut shell, "nosh config unset piece.vpn.icon");
    says(&mut shell, "nosh config unset left");
    assert!(
        !file().contains("left") && !file().contains("icon"),
        "{}",
        file()
    );
}
