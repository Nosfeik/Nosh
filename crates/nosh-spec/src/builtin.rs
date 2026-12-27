//! A few tools by hand and from memory. Never says that an option does
//! not exist: these lists are not whole.

use crate::ValueKind::{
    self, Any, Dir, File, Hash, Header, Host, NewFile, Number, Password, Ports, Text, Url, User,
    Wordlist,
};
use crate::{Known, OptionInfo, Oracle};

struct Tool {
    names: &'static [&'static str],
    /// Options with a value: the names, and what the value is.
    valued: &'static [(&'static [&'static str], ValueKind)],
    arguments: &'static [ValueKind],
}

const TOOLS: &[Tool] = &[
    Tool {
        names: &["nmap"],
        valued: &[
            (&["-p"], Ports),
            (&["-iL"], File),
            (&["-oN", "-oX", "-oG", "-oA"], NewFile),
            (&["--script", "--script-args", "-PS", "-PA", "-PU"], Text),
            (
                &["--min-rate", "--max-rate", "--top-ports", "--max-retries"],
                Number,
            ),
            (&["-e", "-D", "--host-timeout"], Text),
        ],
        arguments: &[Host],
    },
    Tool {
        names: &["ffuf", "feroxbuster", "gobuster", "wfuzz"],
        valued: &[
            (&["-u", "--url"], Url),
            (&["-w", "--wordlist"], Wordlist),
            (&["-H", "--headers"], Header),
            (&["-o", "--output"], NewFile),
            (&["-t", "--threads", "-p", "-rate"], Number),
            (&["-x"], Text),
            (
                &["-mc", "-fc", "-fs", "-ms", "-fw", "-fl", "-ml", "-mw"],
                Text,
            ),
        ],
        arguments: &[Any],
    },
    Tool {
        names: &["nxc", "netexec", "crackmapexec", "cme"],
        valued: &[
            (&["-u", "--username"], User),
            (&["-p", "--password"], Password),
            (&["-H", "--hash"], Hash),
            (&["-d", "--domain", "-x", "-X", "-M", "-o"], Text),
            (&["--port", "-t"], Number),
        ],
        arguments: &[Text, Host],
    },
    Tool {
        names: &["curl"],
        valued: &[
            (&["-H", "--header"], Header),
            (&["-o", "--output"], NewFile),
            (&["-x", "--proxy", "--url", "-e", "--referer"], Url),
            (&["-X", "--request", "-d", "--data", "-A", "-b", "-F"], Text),
            (&["-u", "--user"], User),
            (&["-m", "--max-time", "--connect-timeout"], Number),
        ],
        arguments: &[Url],
    },
    Tool {
        names: &["hashcat"],
        valued: &[
            (&["-m", "--hash-type", "-a", "--attack-mode", "-w"], Number),
            (&["-r", "--rules-file"], File),
            (&["-o", "--outfile"], NewFile),
        ],
        arguments: &[Hash, Wordlist],
    },
    Tool {
        names: &["john"],
        valued: &[(&["--wordlist", "-w"], Wordlist), (&["--format"], Text)],
        arguments: &[File],
    },
    Tool {
        names: &["hydra", "medusa"],
        valued: &[
            (&["-l"], User),
            (&["-p"], Password),
            (&["-L", "-P", "-C", "-M"], Wordlist),
            (&["-s"], Ports),
            (&["-t", "-w"], Number),
        ],
        arguments: &[Host, Text],
    },
    Tool {
        names: &["evil-winrm"],
        valued: &[
            (&["-i", "--ip"], Host),
            (&["-u", "--user"], User),
            (&["-p", "--password"], Password),
            (&["-H", "--hash"], Hash),
            (&["-P", "--port"], Ports),
        ],
        arguments: &[Any],
    },
    Tool {
        names: &["sqlmap"],
        valued: &[
            (&["-u", "--url"], Url),
            (&["-r"], File),
            (&["--level", "--risk", "--threads"], Number),
        ],
        arguments: &[Any],
    },
    Tool {
        names: &["ssh"],
        valued: &[
            (&["-p"], Ports),
            (&["-i", "-F"], File),
            (&["-l"], User),
            (&["-L", "-R", "-D", "-J", "-o"], Text),
        ],
        // After the host comes a command to run there.
        arguments: &[Host, Text],
    },
    Tool {
        names: &["scp", "sftp"],
        valued: &[(&["-P"], Ports), (&["-i", "-F"], File), (&["-o"], Text)],
        arguments: &[Any],
    },
    Tool {
        names: &["sshpass"],
        valued: &[(&["-p"], Password), (&["-f"], File)],
        arguments: &[Any],
    },
    Tool {
        names: &["smbclient", "rpcclient"],
        valued: &[
            (&["-U", "--user"], User),
            (&["-p", "--port"], Ports),
            (&["-c", "--command", "-W"], Text),
            (&["-I"], Host),
        ],
        arguments: &[Any],
    },
    Tool {
        names: &["nc", "ncat", "netcat"],
        valued: &[(&["-p"], Ports), (&["-e", "-s"], Text), (&["-w"], Number)],
        arguments: &[Host, Ports],
    },
    Tool {
        names: &["cd", "pushd"],
        valued: &[],
        arguments: &[Dir],
    },
];

pub struct Builtin;

impl Oracle for Builtin {
    fn option(&self, tool: &str, _before: &[&str], option: &str) -> Known {
        find(tool)
            .and_then(|t| t.valued.iter().find(|(names, _)| names.contains(&option)))
            .map_or(Known::Maybe, |(_, value)| {
                Known::Yes(OptionInfo {
                    value: Some(*value),
                    attached: option.len() == 2,
                })
            })
    }

    fn argument(&self, tool: &str, index: usize) -> ValueKind {
        find(tool)
            .and_then(|t| t.arguments.get(index).or(t.arguments.last()))
            .copied()
            .unwrap_or(Any)
    }
}

fn find(tool: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|t| t.names.contains(&tool))
}
