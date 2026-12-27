use crate::kinds;
use nosh_highlight::paint;

/// `NOSH_LINES=file cargo test -p nosh-highlight look -- --ignored --nocapture`:
/// what each line of a file is painted as.
#[test]
#[ignore = "only to look"]
fn look() {
    let Some(file) = std::env::var_os("NOSH_LINES") else {
        return;
    };
    for line in std::fs::read_to_string(file).unwrap().lines() {
        println!("{line}\n    {}\n", kinds(line));
    }
}

/// `cargo test --release -p nosh-highlight speed -- --ignored --nocapture`:
/// what each step takes with the lines of the bench, on this very disk.
#[test]
#[ignore = "only to look"]
fn speed() {
    use nosh_config::{Config, Depth, Mode, Theme};
    use nosh_core::{Session, Shell};
    use nosh_highlight::{ShellWorld, zsh_lines};
    use std::time::Instant;
    let mut shell = Shell {
        cwd: std::env::current_dir().unwrap(),
        ..Shell::default()
    };
    let path = std::env::var("PATH").unwrap();
    shell.apply(&[b"path".to_vec(), path.into_bytes()]);
    let session = Session::offline(shell);
    let theme = Theme::new(&Config::default(), Mode::Dark, Depth::True);
    for length in [20, 200, 2000, 20_000] {
        let line = nosh_lab_line(length);
        let mut times = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
        let mut regions = 0;
        for _ in 0..500 {
            let shell = session.shell();
            let started = Instant::now();
            let script = nosh_line::parse(&line, nosh_line::Options::default());
            times[0].push(started.elapsed());
            let started = Instant::now();
            let world = ShellWorld::new(&shell, &session.shared, |_| None);
            let painted = paint(&line, usize::MAX, &script, &world, &nosh_spec::Specs);
            times[1].push(started.elapsed());
            let started = Instant::now();
            paint(&line, usize::MAX, &script, &crate::Fake, &nosh_spec::Specs);
            times[3].push(started.elapsed());
            let started = Instant::now();
            let lines = zsh_lines(&line, &painted.regions, &theme, 0, true);
            times[2].push(started.elapsed());
            regions = lines.lines().count();
        }
        let of = |list: &mut Vec<std::time::Duration>| {
            list.sort_unstable();
            (
                list[list.len() / 2],
                list[list.len() * 95 / 100],
                list[list.len() - 1],
            )
        };
        let [parse, painting, writing, alone] = &mut times;
        println!(
            "{length}: {regions} regions\n  read {:?}\n  paint {:?}\n  paint without a disk {:?}\n  write {:?}",
            of(parse),
            of(painting),
            of(alone),
            of(writing)
        );
    }
}

fn nosh_lab_line(length: usize) -> String {
    let pieces = [
        "nmap -p 22,80 ",
        "10.10.10.0/24 ",
        "-oA scan/full ",
        "| grep -v 'a b' ",
        "&& curl -s \"http://$TARGET:8080/a?b=c\" ",
        "-H 'X-A: 1' ",
        "/etc/hosts ",
        "; echo $(id -u) ",
    ];
    let mut line = String::new();
    for piece in pieces.iter().cycle() {
        if line.len() + piece.len() > length {
            break;
        }
        line.push_str(piece);
    }
    line
}

/// Where the time of painting goes, piece by piece.
#[test]
#[ignore = "only to look"]
fn pieces() {
    use nosh_spec::Oracle;
    use std::hint::black_box;
    use std::time::Instant;
    let line = nosh_lab_line(2000);
    let script = nosh_line::parse(&line, nosh_line::Options::default());
    let words: Vec<_> = script.items.iter().filter_map(|i| i.word()).collect();
    let texts: Vec<String> = words.iter().map(|w| w.cook(&line).text).collect();
    let time = |name: &str, run: &dyn Fn()| {
        let mut all: Vec<_> = (0..400)
            .map(|_| {
                let started = Instant::now();
                run();
                started.elapsed()
            })
            .collect();
        all.sort_unstable();
        println!("{name}: {:?}", all[200]);
    };
    println!("{} words, {} commands", words.len(), script.commands.len());
    time("read", &|| {
        black_box(nosh_line::parse(&line, nosh_line::Options::default()));
    });
    time("cook", &|| {
        for word in &words {
            black_box(word.cook(&line));
        }
    });
    time("specs", &|| {
        for name in ["nmap", "grep", "curl", "echo", "id"] {
            for _ in 0..14 {
                if let Some(mut reader) = nosh_spec::Specs.reader(name) {
                    for text in &texts[1..6] {
                        black_box(reader.word(text));
                    }
                }
            }
        }
    });
    let place = nosh_highlight::place();
    for (name, classifier) in nosh_highlight::classify::CLASSIFIERS {
        time(name, &|| {
            for text in &texts {
                black_box(classifier(&nosh_highlight::classify::Subject {
                    text,
                    expanded: Some(text),
                    hint: nosh_spec::ValueKind::Any,
                    kind: "",
                    tool: "nmap",
                    option: None,
                    loose: false,
                    typing: false,
                    digest: None,
                    keywords: &[],
                    place: &place,
                    world: &crate::Fake,
                }));
            }
        });
    }
    time("all", &|| {
        black_box(paint(
            &line,
            usize::MAX,
            &script,
            &crate::Fake,
            &nosh_spec::Specs,
        ));
    });
}
