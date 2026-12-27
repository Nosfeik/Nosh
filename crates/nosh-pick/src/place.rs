//! What is under the cursor of the line editor, for a key that opens a
//! picker: which list goes there, for what, and which piece of the line what
//! is chosen takes the place of.

use nosh_core::Shell;
use nosh_line::{Options, Role, cursor};
use nosh_spec::{Oracle, Seen, Value, What};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Place {
    /// `wordlists`, `files`, `dirs`, `targets`, or nothing.
    pub list: &'static str,
    /// Of a wordlist: `dirs`, `passwords`...
    pub purpose: &'static str,
    /// What is replaced, in bytes of the line. Nothing when both are the same.
    pub from: usize,
    pub to: usize,
    /// What is written there already.
    pub text: String,
    /// It would be stuck to what is before it.
    pub apart: bool,
}

pub fn at(line: &str, cursor: usize, shell: &Shell, oracle: &dyn Oracle) -> Place {
    let script = nosh_line::parse_with(line, options(shell), &shell.aliases);
    let at = cursor::at(&script, line, cursor);
    let word = at
        .word
        .and_then(|item| Some((item.span, item.word()?.cook(line))));
    let mut place = Place {
        from: cursor,
        to: cursor,
        ..Place::default()
    };
    // What the words before say of this one.
    let mut value: Option<&'static Value> = None;
    let mut help = "";
    let mut stuck = 0;
    if let Some(command) = at.command
        && at.role == Role::Arg
        && let Some(name) = command.name.and_then(|n| at.script.items.get(n)?.word())
        && let Some(mut reader) = oracle.reader(&name.cook(line).text)
    {
        for arg in &command.args {
            let Some(item) = at.script.items.get(*arg) else {
                continue;
            };
            if item.span.end >= at.span.start.max(1) {
                break;
            }
            if let Some(word) = item.word() {
                reader.word(&word.cook(line).text);
            }
        }
        match &word {
            None => {
                let next = reader.next();
                help = next.value.map_or("", |v| v.0.text.en);
                value = next.value.map(|v| v.1).or(next.arg.map(|a| &a.value));
            }
            Some((_, cooked)) => match reader.look(&cooked.text) {
                Seen::Value(flag, known) => (value, help) = (Some(known), flag.text.en),
                Seen::Arg(arg) => value = Some(&arg.value),
                Seen::Flags(pieces) => {
                    let last = pieces.last().map(|p| (p.what, p.from));
                    if let Some((What::Value(flag, known), from)) = last {
                        (value, help, stuck) = (Some(known), flag.text.en, from);
                    }
                }
                _ => {}
            },
        }
        if let Some(value) = value {
            (place.list, place.purpose) = list_of(value, help);
            if place.purpose == "dirs" {
                let args = command
                    .args
                    .iter()
                    .filter_map(|a| at.script.items.get(*a)?.word());
                let args = args.map(|w| w.cook(line).text);
                place.purpose = better(reader.command().name, args);
            }
        }
    }

    let Some((span, cooked)) = word else {
        place.apart = line[..cursor].ends_with(|c: char| !c.is_whitespace());
        return place;
    };
    let (mut start, mut end) = (stuck, cooked.text.len());
    if let Some(value) = value {
        let here = cooked.offset(cursor);
        // `a.txt,b.txt`: only the one the cursor is in.
        if !value.list.is_empty() {
            let before = cooked
                .text
                .get(start..here)
                .and_then(|t| t.rfind(value.list));
            start = before.map_or(start, |b| start + b + value.list.len());
            let after = cooked.text.get(here..end).and_then(|t| t.find(value.list));
            end = after.map_or(end, |a| here + a);
        }
        // `list.txt:FUZZ`: the `:FUZZ` stays.
        if place.list == "wordlists"
            && let Some(colon) = cooked.text.get(start..end).and_then(|t| t.rfind(':'))
            && start + colon >= here
            && !cooked.text[start + colon..].contains(['/', '.'])
        {
            end = start + colon;
        }
    }
    let text = cooked.text.get(start..end).unwrap_or_default();
    // An option is not what is being looked for: what is chosen goes after it.
    if text.starts_with('-') && stuck == 0 && value.is_none() || text.contains(nosh_line::HOLE) {
        place.apart = cursor == span.end;
        return place;
    }
    let source = if (start, end) == (0, cooked.text.len()) {
        span
    } else if start == end {
        let at = cooked.source(start, end).start;
        nosh_line::Span::new(at, at)
    } else {
        cooked.source(start, end)
    };
    (place.from, place.to) = (source.start, source.end);
    place.text = text.to_owned();
    place
}

/// The files a line gives to options that want a wordlist, as they are written.
pub fn lists(line: &str, shell: &Shell, oracle: &dyn Oracle) -> Vec<String> {
    let script = nosh_line::parse_with(line, options(shell), &shell.aliases);
    let mut found = Vec::new();
    for command in &script.commands {
        let words = command.name.iter().chain(&command.args);
        let mut words = words.filter_map(|w| script.items.get(*w)?.word());
        let name = words.next().map(|w| w.cook(line).text);
        let Some(mut reader) = name.and_then(|n| oracle.reader(&n)) else {
            continue;
        };
        for word in words {
            let text = word.cook(line).text;
            let (flag, value, part) = match reader.word(&text) {
                Seen::Value(flag, value) => (Some(flag), value, text.as_str()),
                Seen::Arg(arg) => (None, &arg.value, text.as_str()),
                Seen::Flags(pieces) => match pieces.last().map(|p| (p.what, p.from, p.to)) {
                    Some((What::Value(flag, value), from, to)) => {
                        (Some(flag), value, text.get(from..to).unwrap_or_default())
                    }
                    _ => continue,
                },
                _ => continue,
            };
            if list_of(value, flag.map_or("", |f| f.text.en)).0 != "wordlists" {
                continue;
            }
            // `list.txt:FUZZ`
            let path = match part.rsplit_once(':') {
                Some((path, key)) if !key.contains(['/', '.']) => path,
                _ => part,
            };
            if !path.contains(nosh_line::HOLE) {
                found.push(path.to_owned());
            }
        }
    }
    found
}

fn options(shell: &Shell) -> Options {
    Options {
        comments: shell.options.contains("interactivecomments"),
        history: shell.options.contains("banghist"),
    }
}

/// A list for a fuzzer is of folders unless the rest of the line says where
/// the words go.
fn better(command: &str, args: impl Iterator<Item = String>) -> &'static str {
    match command {
        "dns" => return "subdomains",
        "vhost" => return "vhosts",
        _ => {}
    }
    for arg in args {
        let small = arg.to_lowercase();
        if small.starts_with("host:") && arg.contains("FUZZ") {
            return "vhosts";
        }
        if arg.contains("://FUZZ.") {
            return "subdomains";
        }
        if arg.contains("?FUZZ=") || arg.contains("&FUZZ=") {
            return "params";
        }
    }
    "dirs"
}

/// The list that goes with a value. `help` is what the tool says of the
/// option: of `-P FILE` only that says that they are passwords.
fn list_of(value: &'static Value, help: &str) -> (&'static str, &'static str) {
    let help = help.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|w| help.contains(w));
    let of = |kind: &str| -> Option<(&'static str, &'static str)> {
        Some(match kind {
            "wordlist" => ("wordlists", value.purpose),
            "userlist" => ("wordlists", "users"),
            "passlist" => ("wordlists", "passwords"),
            "rules" => ("wordlists", "rules"),
            "mask" => ("wordlists", "masks"),
            "file" if says(&["wordlist"]) => ("wordlists", ""),
            "file" if says(&["passwords"]) => ("wordlists", "passwords"),
            "file" if says(&["usernames", "logins", "users"]) => ("wordlists", "users"),
            "dir" | "outdir" => ("dirs", ""),
            "target" | "host" | "ip" | "cidr" | "hostport" | "domain" | "dc" | "url" => {
                ("targets", "")
            }
            "file" | "targetlist" | "hashfile" | "request" | "config" | "script" | "keyfile"
            | "cert" | "ticket" | "apk" | "pcap" | "binary" | "outfile" => ("files", ""),
            _ => return None,
        })
    };
    let kinds = || std::iter::once(value.kind).chain(value.or.iter().copied());
    // A user or a file of users: whoever asks for a list wants the second.
    kinds()
        .filter_map(|k| of(k.name()))
        .find(|l| l.0 == "wordlists")
        .or_else(|| kinds().find_map(|k| of(k.name())))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nosh_spec::Specs;

    /// `|` is the cursor; what would be replaced comes between brackets.
    fn see(line: &str) -> String {
        let cursor = line.find('|').unwrap();
        let line = line.replacen('|', "", 1);
        let place = at(&line, cursor, &Shell::default(), &Specs);
        format!(
            "{} {} {}[{}]{}{}",
            place.list,
            place.purpose,
            &line[..place.from],
            &line[place.from..place.to],
            &line[place.to..],
            if place.apart { " apart" } else { "" }
        )
    }

    #[test]
    fn the_line_says_which_list_goes_there() {
        for (line, want) in [
            ("ffuf -w |", "wordlists dirs ffuf -w []"),
            ("ffuf -w raft| -u x", "wordlists dirs ffuf -w [raft] -u x"),
            ("ffuf -w ra|ft:FUZZ", "wordlists dirs ffuf -w [raft]:FUZZ"),
            ("ffuf -w a.txt -w |", "wordlists dirs ffuf -w a.txt -w []"),
            ("sudo ffuf -w '|", "wordlists dirs sudo ffuf -w [']"),
            (
                "gobuster dns -w |",
                "wordlists subdomains gobuster dns -w []",
            ),
            (
                "ffuf -u http://FUZZ.x.htb -w |",
                "wordlists subdomains ffuf -u http://FUZZ.x.htb -w []",
            ),
            (
                "ffuf -w | -H 'Host: FUZZ.x'",
                "wordlists vhosts ffuf -w [] -H 'Host: FUZZ.x'",
            ),
            ("gobuster dir -w=|", "wordlists dirs gobuster dir -w=[]"),
            (
                "gobuster dir --wordlist=co|",
                "wordlists dirs gobuster dir --wordlist=[co]",
            ),
            // Nothing known: only what is written there.
            ("cat hos|", "  cat [hos]"),
            ("cat |", "  cat []"),
            ("|", "  []"),
            ("ffuf -w|", "  ffuf -w[] apart"),
            ("cat $HOME/x|", "  cat $HOME/x[] apart"),
            ("cat < in|", "  cat < [in]"),
        ] {
            assert_eq!(see(line), want, "{line}");
        }
    }

    #[test]
    fn the_lists_a_line_uses_are_known() {
        for (line, want) in [
            (
                "ffuf -u x -w ~/a.txt:FUZZ -w '/b c.txt' -o out.txt",
                &["~/a.txt", "/b c.txt"][..],
            ),
            ("sudo hydra -L users.txt ssh://x", &["users.txt"]),
            ("cat a.txt | john --wordlist=/r.txt h", &["/r.txt"]),
            ("ffuf -w $WL -u x", &[]),
            ("cat a.txt", &[]),
        ] {
            assert_eq!(lists(line, &Shell::default(), &Specs), want, "{line}");
        }
    }

    #[test]
    fn a_list_of_users_is_a_wordlist() {
        for (line, want) in [
            ("wpscan -U |", "wordlists users "),
            ("wpscan --passwords |", "wordlists passwords "),
            ("impacket-GetNPUsers -usersfile |", "wordlists users "),
            ("hydra -L |", "wordlists users "),
            ("hydra -P |", "wordlists passwords "),
            ("john --wordlist=|", "wordlists passwords "),
        ] {
            let seen = see(line);
            assert!(seen.starts_with(want), "{line}: {seen}");
        }
    }
}
