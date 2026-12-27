use crate::{peek, shell};
use nosh_lab::{Home, Shell};
use std::time::Duration;

/// nosh's own colors, dark: the accent is theirs, and each role has a hue.
const TEXT: &str = "#dce2ec";
const COMMAND: &str = "#60a5fa";
const RUNNER: &str = "#93c5fd";
const THEIRS: &str = "#f75e7d";
const PATH: &str = "#91d993";
const VAR: &str = "#c99cfc";
const ERROR: &str = "#f2b036";
const STRING: &str = "#a3c4f3";

/// The color of a text on the screen; empty when it has none.
fn fg(shell: &Shell, text: &str) -> String {
    let Some(look) = shell.look(text) else {
        return format!("{text:?} is not there in one color:\n{}", shell.text());
    };
    look.fg
}

#[test]
fn a_line_gets_its_colors_as_it_is_typed() {
    let home = Home::plain().unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    shell.type_text("grep 'a b' 10.10.10.5 | nope x");
    assert_eq!(fg(&shell, "grep"), COMMAND);
    assert_eq!(fg(&shell, "10.10.10.5"), THEIRS);
    assert_eq!(fg(&shell, "a b"), STRING);
    assert_eq!(fg(&shell, "nope"), ERROR);
    assert!(shell.look("nope").unwrap().underline);
    assert_eq!(fg(&shell, " x"), "");
}

#[test]
fn an_edit_in_the_middle_repaints() {
    let home = Home::plain().unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    shell.type_text("caat 10.10.10.5");
    assert_eq!(fg(&shell, "caat"), ERROR);
    // To the start, two to the right, one gone.
    shell.send(b"\x01\x06\x06\x08");
    shell.settle();
    assert_eq!(fg(&shell, "cat"), COMMAND);
    assert_eq!(fg(&shell, "10.10.10.5"), THEIRS);
    shell.send(b"\x15");
    shell.settle();
    shell.type_text("nada x");
    assert_eq!(fg(&shell, "nada"), ERROR);
    assert_eq!(fg(&shell, "x"), "", "nothing is left of the old line");
}

#[test]
fn a_function_is_a_command_that_exists() {
    let home = Home::plain().unwrap();
    // One from the start and one of later: the daemon hears of them in two
    // ways, and there is never only one.
    home.append(".zshrc", "saluda() { print hi }\n").unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    shell.run("despide() { print bye }");
    for (line, name) in [
        ("saluda x", "saluda"),
        ("despide x", "despide"),
        ("target set 10.10.10.5", "target"),
        ("eng show", "eng"),
    ] {
        shell.type_text(line);
        assert_eq!(fg(&shell, name), COMMAND, "{line}");
        assert!(!shell.look(name).unwrap().underline, "{line}");
        shell.send(b"\x15");
        shell.settle();
    }
    // And one that is taken away is not.
    shell.run("unfunction despide");
    shell.type_text("despide x");
    assert_eq!(fg(&shell, "despide"), ERROR);
}

#[test]
fn a_line_that_is_pasted_and_run_at_once_keeps_its_colors() {
    let home = Home::plain().unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    // Without the marks of a paste, all in one write, with its Enter.
    shell.send(b"echo 10.10.10.5 'a b'\r");
    shell.until(5, |s| s.text().contains("a b\n"));
    shell.settle();
    let line = shell.looks("echo 10.10.10.5 'a b'").unwrap();
    assert!(line[0].bold && line[0].fg == COMMAND, "a builtin");
    assert_eq!(line[5].fg, THEIRS);
}

#[test]
fn a_half_written_command_is_not_wrong_until_enter() {
    let home = Home::plain().unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    shell.type_text("whoam");
    assert_eq!(fg(&shell, "whoam"), "#8f99b5");
    shell.enter();
    let first = shell.looks("whoam\n").or_else(|| shell.looks("> whoam"));
    assert_eq!(first.unwrap()[2].fg, ERROR);
}

#[test]
fn many_lines_and_wide_letters() {
    let home = Home::plain().unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    shell.type_text("echo 'ñandú 🕸' 10.0.0.1");
    assert_eq!(fg(&shell, "10.0.0.1"), THEIRS);
    assert_eq!(fg(&shell, "ñandú 🕸"), STRING);
    shell.send(b"\x15");
    // The second line knows that it is inside a quote opened in the first.
    shell.type_text("echo 'one");
    shell.enter();
    shell.type_text("cat' 10.0.0.2");
    assert_eq!(fg(&shell, "cat"), STRING, "\n{}", shell.text());
    assert_eq!(fg(&shell, "10.0.0.2"), THEIRS);
}

#[test]
fn bytes_in_a_shell_without_characters() {
    let mut home = Home::plain().unwrap();
    home.set("LANG", "C").set("LC_ALL", "C");
    let Some(mut shell) = shell(&home) else {
        return;
    };
    shell.type_text("echo 'ñ' 10.0.0.1");
    assert_eq!(fg(&shell, "10.0.0.1"), THEIRS, "\n{}", shell.text());
}

#[test]
fn the_variables_of_the_shell_are_asked_for() {
    let home = Home::plain().unwrap();
    home.write("lists/common.txt", "").unwrap();
    home.append(".zshrc", "TARGET=10.10.10.5 WL=~/lists PASSWD=hunter2\n")
        .unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    shell.type_text("cat $TARGET $NOPE $PASSWD $WL/common.txt $WL/x/no ");
    assert_eq!(fg(&shell, "$TARGET"), THEIRS);
    assert_eq!(fg(&shell, "$NOPE"), ERROR);
    assert_eq!(fg(&shell, "$PASSWD"), VAR);
    assert_eq!(fg(&shell, "common.txt"), PATH);
    assert!(shell.look("/x/no").unwrap().underline);
    // It changes, and the next line knows.
    assert_eq!(
        shell.run("NOPE=1; unset PASSWD; print $_nosh_vars_told"),
        ""
    );
    shell.type_text("cat $NOPE $PASSWD x");
    assert_eq!(fg(&shell, "$NOPE"), VAR);
    assert_eq!(fg(&shell, "$PASSWD"), ERROR);
}

#[test]
fn the_shell_tells_what_changes_in_it() {
    let home = Home::plain().unwrap();
    std::fs::create_dir_all(home.path().join("sub")).unwrap();
    home.write("sub/here", "").unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    shell.type_text("miau here x");
    assert_eq!(fg(&shell, "miau"), ERROR);
    assert_eq!(fg(&shell, "here"), "");
    shell.run("alias miau=cat; cd sub");
    shell.type_text("miau here x");
    assert_eq!(fg(&shell, "miau"), COMMAND);
    assert_eq!(fg(&shell, "here"), PATH);
}

#[test]
fn a_color_changed_in_the_file_changes_in_the_open_shell() {
    let home = Home::plain().unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    shell.type_text("cat 10.10.10.5");
    assert_eq!(fg(&shell, "10.10.10.5"), THEIRS);
    // Nobody touches the shell from here on.
    let file = ".config/nosh/config.toml";
    home.write(file, "[styles]\nip = \"#00ff00\"\n").unwrap();
    let green = |s: &Shell| s.look("10.10.10.5").is_some_and(|l| l.fg == "#00ff00");
    assert!(shell.until(3, green), "still {}", fg(&shell, "10.10.10.5"));
    assert_eq!(fg(&shell, "cat"), COMMAND);

    // A broken file changes nothing, and says why.
    home.write(file, "[styles\nip = 3").unwrap();
    std::thread::sleep(Duration::from_millis(100));
    shell.settle();
    assert!(green(&shell));
    let said = home.nosh(&["config", "check"]).unwrap();
    assert!(said.contains("config.toml:1: "), "{said}");

    home.write(file, "theme = \"light\"\n").unwrap();
    let light = |s: &Shell| s.look("10.10.10.5").is_some_and(|l| l.fg == "#d11f42");
    assert!(shell.until(3, light), "still {}", fg(&shell, "10.10.10.5"));

    home.write(file, "commands = \"off\"\n").unwrap();
    let off = |s: &Shell| s.look("10.10.10.5").is_some_and(|l| l.fg.is_empty());
    assert!(shell.until(3, off), "still {}", fg(&shell, "10.10.10.5"));

    std::fs::remove_file(home.path().join(file)).unwrap();
    let back = |s: &Shell| s.look("10.10.10.5").is_some_and(|l| l.fg == THEIRS);
    assert!(shell.until(3, back), "still {}", fg(&shell, "10.10.10.5"));
}

#[test]
fn the_variables_win_over_the_file() {
    let home = Home::plain().unwrap();
    home.write(
        ".config/nosh/config.toml",
        "[styles]\nip = \"#00ff00\"\ncommand = \"#0000ff\"\n",
    )
    .unwrap();
    home.write(
        ".zshrc",
        "PS1='> '\ntypeset -A NOSH_STYLES=( ip '#ff0000 bold' )\nsource $NOSH_LAB_PLUGIN\n",
    )
    .unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    shell.type_text("cat 10.10.10.5 x");
    assert_eq!(fg(&shell, "10.10.10.5"), "#ff0000");
    assert_eq!(fg(&shell, "cat"), "#0000ff");
    // Any key of the file, for this shell only.
    shell.run("NOSH_ACCENT=teal");
    shell.type_text("cat 10.10.10.5:80 x");
    assert_eq!(fg(&shell, "80"), "#3fd0bd");
    // Off and on again, by hand.
    shell.run("NOSH_HIGHLIGHT=0");
    shell.type_text("cat 10.10.10.5");
    assert_eq!(fg(&shell, "10.10.10.5"), "");
    shell.run("NOSH_HIGHLIGHT=1");
    shell.type_text("cat 10.10.10.5");
    assert_eq!(fg(&shell, "10.10.10.5"), "#ff0000");
}

#[test]
fn what_is_selected_or_pasted_is_still_seen() {
    let home = Home::plain().unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    shell.type_text("cat 10.10.10.5");
    // The mark, and back to the start of the line.
    shell.send(b"\x00\x01");
    shell.settle();
    let look = shell.look("10.10.10.5").unwrap();
    assert!(look.inverse, "{look:?}");
    assert_eq!(look.fg, THEIRS);
    shell.send(b"\x07\x05\x15");
    shell.settle();
    shell.paste("cat 10.10.10.6");
    assert!(shell.look("10.10.10.6").unwrap().inverse);
    shell.type_text(" x");
    let look = shell.look("10.10.10.6").unwrap();
    assert!(!look.inverse && look.fg == THEIRS, "{look:?}");
}

#[test]
fn in_a_shell_like_yours() {
    let home = Home::like_yours().unwrap();
    home.write(".zsh_history", ": 1:0;echo 10.10.10.5 suggested\n")
        .unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    shell.type_text("echo 10.10.10.5");
    assert_eq!(fg(&shell, "10.10.10.5"), THEIRS);
    // The suggestion is there, in its own color.
    let ghost = shell.look("suggested").map(|s| s.fg);
    if peek(&mut shell, "print $+functions[_zsh_autosuggest_start]") == "1" {
        assert!(ghost.is_some_and(|c| c != THEIRS && c != TEXT && !c.is_empty()));
        shell.type_text("echo 10.10.10.5");
        shell.send(b"\x05"); // End takes it
        shell.settle();
        assert_eq!(fg(&shell, "10.10.10.5"), THEIRS);
        assert_eq!(fg(&shell, "suggested"), "");
        shell.send(b"\x15");
    }
    // Only one paints.
    if peek(&mut shell, "print $+functions[_zsh_highlight]") == "1" {
        assert_eq!(peek(&mut shell, "print $+functions[_nosh_hl_theirs]"), "1");
        shell.type_text("echo 10.10.10.5 'x'");
        let seen = shell.run("true").len();
        assert_eq!(seen, 0);
    }
    // ESC ESC puts sudo in front.
    if peek(&mut shell, "print $+widgets[sudo-command-line]") == "1" {
        shell.type_text("echo 10.10.10.5");
        shell.send(b"\x1b\x1b");
        shell.settle();
        assert!(
            shell.text().contains("sudo echo 10.10.10.5"),
            "\n{}",
            shell.text()
        );
        assert_eq!(fg(&shell, "sudo"), RUNNER);
        assert_eq!(fg(&shell, "10.10.10.5"), THEIRS);
        shell.send(b"\x15");
    }
    // fzf's Ctrl-R still opens, and what it brings is painted.
    if peek(&mut shell, "print $+widgets[fzf-history-widget]") == "1" {
        // A key that comes before the prompt is not for it.
        shell.quiet(Duration::from_millis(400));
        shell.send(b"\x12");
        assert!(
            shell.until(5, |s| s.text().contains("suggested")),
            "\n{}",
            shell.text()
        );
        shell.settle();
        shell.send(b"suggested");
        shell.quiet(std::time::Duration::from_millis(300));
        shell.send(b"\r");
        let brought = |s: &Shell| {
            s.look("10.10.10.5 suggested").is_none()
                && s.look("10.10.10.5").is_some_and(|l| l.fg == THEIRS)
        };
        assert!(shell.until(5, brought), "\n{}", shell.text());
    }
}

#[test]
fn the_colors_follow_the_background_of_the_terminal() {
    let mut home = Home::plain().unwrap();
    home.background = Some("rgb:fafa/fafa/fbfb".to_owned());
    let Some(mut shell) = shell(&home) else {
        return;
    };
    shell.type_text("cat 10.10.10.5");
    assert_eq!(fg(&shell, "10.10.10.5"), "#d11f42");
    assert_eq!(
        shell.text().trim(),
        "> cat 10.10.10.5",
        "the answer is not text"
    );
    // The terminal goes dark while the line is open, and says so.
    shell.background = Some("rgb:1616/1818/1d1d".to_owned());
    shell.send(b"\x1b[?997;1n");
    let dark = |s: &Shell| s.look("10.10.10.5").is_some_and(|l| l.fg == THEIRS);
    assert!(shell.until(3, dark), "\n{}", shell.text());
    assert_eq!(shell.text().trim(), "> cat 10.10.10.5");
    // What runs does not get the notices.
    let asked = shell.raw.windows(8).filter(|w| w == b"\x1b[?2031h").count();
    shell.run("true");
    let left = shell.raw.windows(8).filter(|w| w == b"\x1b[?2031l").count();
    assert!(left >= asked, "{left} of {asked}");
}

/// A key that changes no color does not redraw, and the colors that were there
/// are still right after any edit.
#[test]
fn plain_letters_leave_the_colors_alone() {
    let home = Home::plain().unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    shell.type_text("echo 10.10.10.5 hola que tal");
    assert_eq!(fg(&shell, "10.10.10.5"), THEIRS);
    assert_eq!(fg(&shell, " hola que tal"), "");
    // A word taken back and put again, all in one go: ^W ^Y.
    shell.send(b"\x17\x17\x17\x17");
    shell.settle();
    shell.send(b"\x19");
    shell.settle();
    assert_eq!(fg(&shell, "10.10.10.5"), THEIRS, "\n{}", shell.text());
    shell.send(b"\x01\x0b\x19 ");
    shell.settle();
    assert_eq!(fg(&shell, "10.10.10.5"), THEIRS, "\n{}", shell.text());
    assert!(shell.look("echo").unwrap().bold);
}

#[test]
fn a_line_inside_a_line() {
    let home = Home::plain().unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    shell.type_text("sh -c \"nope 10.10.10.5 | cat\" ");
    assert_eq!(fg(&shell, "nope"), ERROR);
    assert_eq!(fg(&shell, "10.10.10.5"), THEIRS);
    assert_eq!(fg(&shell, "cat"), COMMAND);
}

/// The target is asked for by itself, and is seen when it changes.
#[test]
fn the_target_is_told_from_the_others() {
    let home = Home::plain().unwrap();
    home.append(".zshrc", "TARGET=10.10.10.5\n").unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    shell.type_text("echo 10.10.10.5 10.10.10.6 ");
    let look = |shell: &Shell, text: &str| shell.look(text).unwrap();
    assert_eq!(look(&shell, "10.10.10.5").bg, "#482732");
    assert_eq!(look(&shell, "10.10.10.5").fg, "#f46b88");
    assert_eq!(look(&shell, "10.10.10.6").bg, "");
    shell.run("TARGET=10.10.10.6");
    shell.type_text("echo 10.10.10.5 10.10.10.6 ");
    assert_eq!(look(&shell, "10.10.10.5").bg, "");
    assert_eq!(look(&shell, "10.10.10.6").bg, "#482732");
}

/// The engagement says who is out of it, and an open line hears of it.
#[test]
fn a_host_out_of_the_engagement() {
    let home = Home::plain().unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    shell.type_text("nmap 10.10.11.42 10.10.12.42 ");
    assert!(!shell.look("10.10.12.42").unwrap().underline);
    home.nosh(&["eng", "new", "olmeca"]).unwrap();
    home.nosh(&["target", "set", "10.10.11.42"]).unwrap();
    let told = |s: &Shell| s.look("10.10.12.42").is_some_and(|l| l.underline);
    assert!(shell.until(5, told), "\n{}", shell.text());
    shell.settle();
    let target = shell.look("10.10.11.42").unwrap();
    assert!(!target.underline && target.bg == "#482732", "{target:?}");
}

/// Typing a whole line, a key at a time, no key turns anything into an error
/// that the next one takes back.
#[test]
fn a_right_line_never_blinks() {
    let home = Home::plain().unwrap();
    home.write("loot/x", "").unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    let line = "find loot -name x -exec grep -Hn pass {} \\; | sort -u > out.txt";
    for key in line.chars() {
        shell.send(key.to_string().as_bytes());
        shell.settle();
        let wrong = shell
            .looks(shell.text().trim_end().trim_start_matches("> "))
            .unwrap_or_default()
            .iter()
            .any(|l| l.fg == ERROR);
        assert!(!wrong, "\n{}", shell.text());
    }
}

#[test]
fn cd_looks_where_the_shell_does() {
    let home = Home::plain().unwrap();
    std::fs::create_dir_all(home.path().join("proyectos/olmeca")).unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    shell.type_text("cd olmeca ");
    assert_eq!(fg(&shell, "olmeca"), ERROR);
    shell.run("cdpath=( ~/proyectos )");
    shell.type_text("cd olmeca ");
    assert_eq!(fg(&shell, "olmeca"), "");
}
