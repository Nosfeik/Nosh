//! The same lines, cut by nosh and by zsh itself with `${(Z+Cn+)line}`: the
//! words have to be the same. Skipped where there is no zsh.

use nosh_line::{Item, ItemKind, Options, Script};
use std::io::Write;
use std::process::{Command, Stdio};

/// zsh's own cut of each line, comments left out, newlines as spaces.
fn zsh(lines: &[String]) -> Option<Vec<Vec<String>>> {
    let program = r#"
        setopt extended_glob
        while IFS= read -r -d $'\0' line; do
            words=( "${(@Z+Cn+)line}" )
            print -rn -- "${(pj:\1:)words}"$'\2'
        done"#;
    let mut child = Command::new("zsh")
        .args(["-f", "-c", program])
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let mut input = Vec::new();
    for line in lines {
        input.extend(line.as_bytes());
        input.push(0);
    }
    let mut stdin = child.stdin.take()?;
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    let output = child.wait_with_output().ok()?;
    writer.join().ok()?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    Some(
        text.split_terminator('\u{2}')
            .map(|line| {
                line.split('\u{1}')
                    .filter(|w| !w.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .collect(),
    )
}

fn nosh(line: &str) -> Vec<String> {
    let script: Script = nosh_line::parse(line, Options::default());
    script
        .items
        .iter()
        .filter(|i| !matches!(i.kind, ItemKind::Comment))
        .filter(|i| i.span.of(line) != "\n")
        .map(|i: &Item| i.span.of(line).to_owned())
        .collect()
}

/// zsh joins `name=(` in one word; so do we to compare. It also writes some
/// signs in its own way (`&!` as `&|`).
fn even(words: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in words {
        if word == "("
            && out
                .last()
                .is_some_and(|w| nosh_line::expand::assignment(w) == Some(w.len()))
        {
            if let Some(last) = out.last_mut() {
                last.push('(');
            }
            continue;
        }
        match word.as_str() {
            "&!" => out.push("&|".to_owned()),
            "&>>" => out.push(">>&".to_owned()),
            ">&|" => out.push("&>|".to_owned()),
            "()" => out.extend(["(".to_owned(), ")".to_owned()]),
            _ => out.push(word.trim_end().to_owned()),
        }
    }
    out
}

fn compare(lines: &[String]) {
    let Some(theirs) = zsh(lines) else {
        eprintln!("no zsh here: skipped");
        return;
    };
    assert_eq!(theirs.len(), lines.len());
    let wrong: Vec<String> = lines
        .iter()
        .zip(theirs)
        .filter_map(|(line, theirs)| {
            let (ours, theirs) = (even(nosh(line)), even(theirs));
            (ours != theirs).then(|| format!("{line:?}\n   zsh {theirs:?}\n  nosh {ours:?}"))
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "{} of {} differ:\n{}",
        wrong.len(),
        lines.len(),
        wrong
            .iter()
            .take(25)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn real_lines_are_cut_like_zsh() {
    let lines: Vec<String> = include_str!("corpus.txt")
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| l.replace("\\n", "\n"))
        .collect();
    compare(&lines);
}

/// Lines made of random pieces: what nobody would think of writing down.
#[test]
fn made_up_lines_are_cut_like_zsh() {
    const PIECES: &[&str] = &[
        "nmap",
        "-sV",
        "10.10.10.0/24",
        " ",
        " ",
        " ",
        " ",
        "|",
        ";",
        "&&",
        "||",
        "'a b'",
        "\"c d\"",
        "\"$x y\"",
        "$x",
        "${x}",
        "${x:-y z}",
        "$(id -u)",
        "`id`",
        "a=b",
        "x",
        ">",
        ">>",
        "2>&1",
        "<",
        "f",
        "\\ ",
        "\\'",
        "*",
        "?",
        "[a-z]",
        "x{a,b}",
        "~",
        "/etc/passwd",
        "&",
        "#",
        "http://a/b?c=d",
        "ñ",
        "$((1+2))",
        "<(ls)",
        "-p",
        "80,443",
        "%",
        "@",
        ":",
        "+",
        "^",
        "$'a\\'b'",
        "\"\\\"\"",
    ];
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = |most: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % most as u64) as usize
    };
    let lines: Vec<String> = (0..3000)
        .map(|_| {
            let length = 1 + next(14);
            (0..length).map(|_| PIECES[next(PIECES.len())]).collect()
        })
        .collect();
    compare(&lines);
}

/// Whatever is thrown at it, the reader ends, and its pieces are in order and
/// inside the line.
#[test]
fn garbage_never_breaks_the_reader() {
    const SIGNS: &[u8] = b"$(){}[]<>|&;'\"`\\ \n!#=~*?,.-ab1:/@";
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    for round in 0..20_000 {
        let length = 1 + round % 60;
        let line: String = (0..length)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                match seed % 40 {
                    0 => 'ñ',
                    1 => '🕸',
                    n => {
                        char::from(SIGNS[(seed >> 8) as usize % SIGNS.len() + usize::from(n > 90)])
                    }
                }
            })
            .collect();
        let script = nosh_line::parse(&line, Options::default());
        let mut at = 0;
        for item in &script.items {
            assert!(
                item.span.start >= at && item.span.end <= line.len(),
                "{line:?}"
            );
            assert!(line.is_char_boundary(item.span.start), "{line:?}");
            assert!(line.is_char_boundary(item.span.end), "{line:?}");
            at = item.span.end;
            if let Some(word) = item.word() {
                let mut inside = word.span.start;
                for part in &word.parts {
                    assert_eq!(part.span.start, inside, "{line:?}");
                    inside = part.span.end;
                }
                assert_eq!(inside, word.span.end, "{line:?}");
                word.cook(&line);
            }
        }
        for cursor in (0..=line.len()).filter(|c| line.is_char_boundary(*c)) {
            nosh_line::cursor::at(&script, &line, cursor);
        }
    }
}

#[test]
fn a_wall_of_brackets_is_quick() {
    let start = std::time::Instant::now();
    for wall in [
        "$(", "(", "{", "${", "\"$(", "((", "[", "`", "$((", "<(", "{a,", "a=(",
    ] {
        nosh_line::parse(&wall.repeat(5000), Options::default());
    }
    assert!(start.elapsed().as_millis() < 1500, "{:?}", start.elapsed());
}
