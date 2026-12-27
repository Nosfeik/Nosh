//! What is known by heart of the tools of every day: those that have no spec,
//! and those whose spec is a draft that nobody has read yet. Written by hand,
//! only where it is certain. A tool with a reviewed spec never gets here.

use nosh_spec::ValueKind::{
    self, Any, Dir, File, Hash, Host, NewFile, Number, Password, Ports, Text, Url, User, Wordlist,
};

pub struct Habit {
    names: &'static [&'static str],
    /// The options that take a value, and what it is.
    valued: &'static [(&'static [&'static str], ValueKind)],
    /// The arguments in order; the last one stands for the rest.
    arguments: &'static [ValueKind],
    /// The options whose value only counts stuck to them: the `-pSecret` of
    /// mysql.
    stuck: &'static [(&'static str, ValueKind)],
}

impl Habit {
    pub fn stuck(&self, name: &str) -> Option<ValueKind> {
        self.stuck
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, value)| *value)
    }

    pub fn option(&self, name: &str) -> Option<ValueKind> {
        self.valued
            .iter()
            .find(|(names, _)| names.contains(&name))
            .map(|(_, value)| *value)
    }

    pub fn argument(&self, index: usize) -> ValueKind {
        self.arguments
            .get(index)
            .or(self.arguments.last())
            .copied()
            .unwrap_or(Any)
    }
}

pub fn find(tool: &str) -> Option<&'static Habit> {
    HABITS.iter().find(|h| h.names.contains(&tool))
}

/// `python3 poc.py`: they run a script, and what follows is its own.
pub fn is_interpreter(tool: &str) -> bool {
    matches!(
        tool,
        "python" | "python2" | "python3" | "ruby" | "perl" | "node" | "bash" | "sh" | "zsh"
    )
}

/// The value of an option of a prefix (`sudo -u`), or its own word when the
/// option is empty (`timeout 10s`).
pub fn prefix_value(prefix: &str, option: &str) -> ValueKind {
    match (prefix, option) {
        (_, "-C" | "--chdir" | "-D" | "-R" | "--chroot" | "--wd" | "--root")
            if matches!(prefix, "env" | "sudo" | "unshare") =>
        {
            Dir
        }
        ("chroot", "") => Dir,
        ("proxychains" | "proxychains4" | "proxychains-ng", "-f") => File,
        ("strace" | "ltrace", "-o") => NewFile,
        ("xargs", "-a" | "--arg-file") => File,
        ("rlwrap", "-f") => File,
        _ => Text,
    }
}

const fn habit(
    names: &'static [&'static str],
    valued: &'static [(&'static [&'static str], ValueKind)],
    arguments: &'static [ValueKind],
) -> Habit {
    Habit {
        names,
        valued,
        arguments,
        stuck: &[],
    }
}

const HABITS: &[Habit] = &[
    // They read files.
    habit(
        &["cat", "tac", "zcat", "gunzip", "source", ".", "rmdir"],
        &[],
        &[File],
    ),
    habit(
        &["head", "tail"],
        &[(&["-n", "-c", "-s", "--lines", "--bytes", "--pid"], Text)],
        &[File],
    ),
    habit(
        &["less", "more"],
        &[(
            &[
                "-b", "-h", "-j", "-k", "-n", "-o", "-O", "-p", "-P", "-t", "-T", "-x", "-y", "-z",
                "-D",
            ],
            Text,
        )],
        &[File],
    ),
    habit(
        &["bat"],
        &[(
            &[
                "-l",
                "--language",
                "-H",
                "--highlight-line",
                "--tabs",
                "--wrap",
                "--style",
                "--theme",
                "-r",
                "--line-range",
                "--color",
                "--decorations",
                "--paging",
                "-m",
                "--map-syntax",
                "--file-name",
                "--terminal-width",
            ],
            Text,
        )],
        &[File],
    ),
    habit(
        &["file"],
        &[(&["-F", "-m", "-P", "-e", "-f"], Text)],
        &[File],
    ),
    habit(
        &["stat"],
        &[(&["-c", "--format", "-f", "--printf"], Text)],
        &[File],
    ),
    habit(
        &["strings"],
        &[(
            &["-n", "-e", "-t", "-T", "-s", "--bytes", "--encoding"],
            Text,
        )],
        &[File],
    ),
    habit(
        &[
            "md5sum",
            "sha1sum",
            "sha224sum",
            "sha256sum",
            "sha384sum",
            "sha512sum",
            "b2sum",
            "cksum",
        ],
        &[],
        &[File],
    ),
    habit(
        &["wc", "nl"],
        &[(&["--files0-from", "-w", "-s", "-v", "-b", "-i", "-n"], Text)],
        &[File],
    ),
    habit(
        &["sort"],
        &[
            (&["-k", "-t", "-S", "-T", "--key", "--parallel"], Text),
            (&["-o", "--output"], NewFile),
        ],
        &[File],
    ),
    habit(
        &["cut"],
        &[(&["-d", "-f", "-c", "-b", "--output-delimiter"], Text)],
        &[File],
    ),
    habit(
        &["chmod", "chown", "chgrp"],
        &[(&["--reference"], File)],
        &[Text, File],
    ),
    habit(
        &["grep", "egrep", "fgrep", "zgrep"],
        &[
            (
                &[
                    "-e",
                    "--regexp",
                    "-A",
                    "-B",
                    "-C",
                    "-m",
                    "--include",
                    "--exclude",
                    "--exclude-dir",
                    "-d",
                    "-D",
                    "--color",
                    "--label",
                ],
                Text,
            ),
            (&["-f", "--file"], File),
        ],
        &[Text, Any],
    ),
    habit(
        &["sed"],
        &[(&["-e", "--expression", "-l"], Text), (&["-f"], File)],
        &[Text, Any],
    ),
    habit(
        &["awk", "gawk", "mawk"],
        &[(&["-F", "-v"], Text), (&["-f"], File)],
        &[Text, Any],
    ),
    habit(
        &["jq"],
        &[
            (&["--indent", "--tab"], Text),
            (&["-f", "--from-file"], File),
        ],
        &[Text, Any],
    ),
    // They write.
    // `mkdir -p` makes what is missing on the way.
    habit(&["mkdir"], &[(&["-m", "--mode"], Text)], &[Any]),
    habit(
        &["touch"],
        &[(&["-d", "-t", "--date"], Text), (&["-r"], File)],
        &[NewFile],
    ),
    habit(&["tee"], &[], &[NewFile]),
    habit(
        &["vim", "nvim", "vi", "nano", "micro"],
        &[(&["-c", "-S", "--cmd"], Text)],
        &[NewFile],
    ),
    habit(&["dd"], &[], &[Any]),
    habit(&["cd", "pushd"], &[], &[Dir]),
    // Scripts, and what is theirs after it.
    habit(
        &["python", "python2", "python3"],
        &[(&["-c", "-m", "-W", "-X"], Text)],
        &[File, Any],
    ),
    habit(
        &["ruby", "perl", "node"],
        &[(&["-e", "-E", "-I", "-r", "-M"], Text)],
        &[File, Any],
    ),
    habit(
        &["bash", "sh", "zsh", "dash", "ash", "ksh"],
        &[
            (&["-o", "-O", "+O", "+o"], Text),
            (&["--rcfile", "--init-file"], File),
        ],
        &[File, Any],
    ),
    habit(&["echo", "print", "printf"], &[], &[Any]),
    // The network.
    habit(
        &["ssh", "mosh"],
        &[
            (&["-p", "-D"], Ports),
            (&["-i", "-F", "-S"], File),
            (&["-E"], NewFile),
            (&["-l"], User),
            (&["-J"], Host),
            (
                &["-L", "-R", "-W", "-w"],
                // Told apart by its shape: `8080:127.0.0.1:80`.
                Any,
            ),
            (
                &["-o", "-b", "-B", "-c", "-e", "-I", "-m", "-O", "-Q"],
                Text,
            ),
        ],
        &[Host, Any],
    ),
    habit(
        &["scp", "sftp", "rsync"],
        &[
            (&["-P"], Ports),
            (&["-i", "-F"], File),
            (&["-J"], Host),
            (
                &[
                    "-o",
                    "-c",
                    "-l",
                    "-S",
                    "-e",
                    "--exclude",
                    "--include",
                    "--rsh",
                ],
                Text,
            ),
        ],
        &[Any],
    ),
    habit(
        &["ping", "ping6", "arping"],
        &[
            (
                &[
                    "-c", "-i", "-W", "-w", "-s", "-t", "-l", "-m", "-p", "-Q", "-M",
                ],
                Number,
            ),
            (&["-I"], Any),
        ],
        &[Host],
    ),
    habit(
        &["traceroute", "tracepath", "mtr"],
        &[
            (&["-m", "-q", "-w", "-f", "-c", "-i"], Number),
            (&["-p", "-P"], Ports),
        ],
        &[Host, Number],
    ),
    habit(
        &["telnet"],
        &[(&["-l"], User), (&["-e", "-b"], Text)],
        &[Host, Ports],
    ),
    habit(
        &["ftp"],
        &[(&["-P"], Ports), (&["-u"], Any)],
        &[Host, Ports],
    ),
    habit(
        &["host", "nslookup"],
        &[(&["-t", "-c", "-R", "-W"], Text)],
        &[Host],
    ),
    habit(
        &["dig", "drill", "dog"],
        &[
            (&["-p"], Ports),
            (&["-x"], Host),
            (&["-t", "-c", "-k", "-y"], Text),
            (&["-f"], File),
        ],
        &[Any],
    ),
    habit(
        &["tcpdump"],
        &[
            (&["-i", "--interface"], Any),
            (&["-r"], File),
            (&["-w"], NewFile),
            (&["-c", "-s", "-C", "-W", "-G", "-B"], Number),
            (&["-Z"], User),
        ],
        &[Any],
    ),
    habit(&["ip"], &[], &[Any]),
    habit(
        &["nxc", "netexec", "crackmapexec", "cme"],
        &[
            (&["-u", "--username"], User),
            (&["-p", "--password"], Password),
            (&["-H", "--hash"], Hash),
            (&["-d", "--domain", "--kdcHost", "--dns-server"], Host),
            (&["--aesKey", "--key-file"], Password),
            (&["--port", "--local-port"], Ports),
            (
                &["-t", "--threads", "--timeout", "--rid-brute", "--jitter"],
                Number,
            ),
            (
                &[
                    "-x",
                    "-X",
                    "-M",
                    "-o",
                    "--get-file",
                    "--put-file",
                    "--share",
                    "-q",
                ],
                Text,
            ),
            (&["--log"], NewFile),
        ],
        &[Text, Host],
    ),
    habit(
        &["certipy"],
        &[
            (&["-u", "-username", "-account"], User),
            (&["-p", "-password", "-pfx-password"], Password),
            (&["-hashes", "-aes"], Hash),
            (
                &[
                    "-target",
                    "-dc-ip",
                    "-dc-host",
                    "-target-ip",
                    "-ns",
                    "-domain",
                ],
                Host,
            ),
            (&["-pfx", "-ca-pfx"], File),
            (&["-out", "-output"], NewFile),
            (
                &[
                    "-ca",
                    "-template",
                    "-upn",
                    "-dns",
                    "-sid",
                    "-on-behalf-of",
                    "-subject",
                ],
                Text,
            ),
            (&["-timeout"], Number),
        ],
        &[Text],
    ),
    habit(
        &["kerbrute"],
        &[
            (&["-d", "--domain", "--dc"], Host),
            (&["-o", "--output"], NewFile),
            (&["-t", "--threads", "--delay"], Number),
        ],
        &[Text, Any],
    ),
    habit(
        &["msfvenom"],
        &[
            (
                &[
                    "-p",
                    "--payload",
                    "-f",
                    "--format",
                    "-e",
                    "--encoder",
                    "-a",
                    "--arch",
                ],
                Text,
            ),
            (
                &["--platform", "-b", "--bad-chars", "-v", "--var-name"],
                Text,
            ),
            (&["-o", "--out"], NewFile),
            (&["-x", "--template", "-c", "--add-code"], File),
            (
                &["-i", "--iterations", "-s", "--space", "-n", "--nopsled"],
                Number,
            ),
        ],
        &[Any],
    ),
    // Theirs.
    habit(
        &["hydra"],
        &[
            (&["-l"], User),
            (&["-p"], Password),
            (&["-L", "-P", "-C"], Wordlist),
            (&["-M", "-R"], File),
            (&["-s"], Ports),
            (&["-t", "-T", "-w", "-W", "-c"], Number),
            (&["-o"], NewFile),
            (&["-e", "-x", "-m", "-b"], Text),
        ],
        &[Host, Text, Any],
    ),
    habit(
        &["medusa"],
        &[
            (&["-h"], Host),
            (&["-H"], File),
            (&["-u"], User),
            (&["-p"], Password),
            (&["-U", "-P", "-C"], Wordlist),
            (&["-n"], Ports),
            (&["-O"], NewFile),
            (&["-t", "-T", "-v", "-w", "-r", "-R", "-c"], Number),
            (&["-e", "-M", "-m", "-Z", "-g"], Text),
        ],
        &[Any],
    ),
    habit(
        &["evil-winrm"],
        &[
            (&["-i", "--ip"], Host),
            (&["-u", "--user"], User),
            (&["-p", "--password"], Password),
            (&["-H", "--hash"], Hash),
            (&["-P", "--port"], Ports),
            (&["-s", "--scripts", "-e", "--executables"], Dir),
            (&["-c", "--pub-key", "-k", "--priv-key"], File),
            (&["-r", "--realm", "--spn", "-U", "--url", "-a"], Text),
        ],
        &[Any],
    ),
    habit(
        &["nc", "ncat", "netcat"],
        &[
            (&["-p"], Ports),
            (&["-s"], Host),
            (&["-w", "-q", "-i"], Number),
            (&["-e", "-c", "-X", "-T", "-O", "-I"], Text),
            (&["-x"], Url),
        ],
        &[Host, Ports],
    ),
    habit(
        &["sshpass"],
        &[(&["-p"], Password), (&["-f"], File), (&["-d", "-P"], Text)],
        &[Any],
    ),
    habit(
        &[
            "ldapsearch",
            "ldapwhoami",
            "ldapmodify",
            "ldapadd",
            "ldappasswd",
        ],
        &[
            (&["-H"], Url),
            (&["-h"], Host),
            (&["-p"], Ports),
            (&["-w"], Password),
            (&["-y", "-f"], File),
            (
                &[
                    "-D", "-b", "-s", "-a", "-o", "-E", "-e", "-Y", "-U", "-R", "-X", "-S",
                ],
                Text,
            ),
            (&["-l", "-z", "-d", "-P"], Number),
        ],
        &[Text],
    ),
    habit(
        &["snmpwalk", "snmpget", "snmpbulkwalk", "snmpset"],
        &[
            (&["-c", "-A", "-X"], Password),
            (&["-u"], User),
            (&["-v", "-l", "-a", "-x", "-n", "-O", "-m", "-M"], Text),
            (&["-t", "-r"], Number),
        ],
        &[Host, Text],
    ),
    habit(
        &["onesixtyone"],
        &[(&["-c", "-i"], File), (&["-o"], NewFile), (&["-w"], Number)],
        &[Host, Text],
    ),
    habit(
        &["masscan"],
        &[
            (&["-p", "--ports"], Ports),
            (&["--rate", "--max-rate", "--wait", "--retries"], Number),
            (&["-iL", "--includefile", "--excludefile", "-c"], File),
            (&["-oX", "-oL", "-oJ", "-oG", "-oB"], NewFile),
            (
                &[
                    "-e",
                    "--interface",
                    "--router-mac",
                    "--router-ip",
                    "--adapter-ip",
                ],
                Any,
            ),
            (&["--exclude"], Host),
        ],
        &[Host],
    ),
    habit(
        &["rustscan"],
        &[
            (&["-a", "--addresses"], Host),
            (&["-p", "--ports"], Ports),
            (
                &["-b", "-t", "-u", "--batch-size", "--timeout", "--ulimit"],
                Number,
            ),
            (&["-r", "--range", "--scripts", "--scan-order"], Text),
        ],
        &[Text],
    ),
    Habit {
        names: &["mysql", "mariadb", "mysqldump"],
        valued: &[
            (&["-h", "--host"], Host),
            (&["-u", "--user"], User),
            (&["-P", "--port"], Ports),
            (&["-D", "--database", "-e", "--execute"], Text),
        ],
        arguments: &[Text],
        stuck: &[("-p", Password), ("--password", Password)],
    },
    habit(
        &["psql", "pg_dump"],
        &[
            (&["-h", "--host"], Host),
            (&["-U", "--username"], User),
            (&["-p", "--port"], Ports),
            (&["-f", "--file"], File),
            (&["-o"], NewFile),
            (&["-d", "--dbname", "-c", "--command", "-v"], Text),
        ],
        &[Text],
    ),
    habit(
        &["redis-cli"],
        &[
            (&["-h"], Host),
            (&["-p"], Ports),
            (&["-a", "--pass"], Password),
            (&["-u"], Url),
            (&["-n", "-r", "-i"], Number),
            (&["--user"], User),
        ],
        &[Text],
    ),
    habit(
        &["enum4linux"],
        &[
            (&["-u"], User),
            (&["-p"], Password),
            (&["-w", "-k", "-s", "-R", "-K"], Text),
        ],
        &[Host],
    ),
    habit(
        &["rdesktop"],
        &[
            (&["-u"], User),
            (&["-p"], Password),
            (
                &["-d", "-g", "-k", "-r", "-a", "-x", "-s", "-n", "-T", "-c"],
                Text,
            ),
        ],
        &[Host],
    ),
    habit(
        &["nbtscan"],
        &[(&["-f"], File), (&["-t", "-T", "-b", "-m"], Number)],
        &[Host],
    ),
    habit(
        &["whois"],
        &[(&["-h", "--host"], Host), (&["-p", "--port"], Ports)],
        &[Host],
    ),
    // Containers.
    habit(
        &["docker", "podman", "nerdctl"],
        &[
            (&["-p", "--publish"], Ports),
            (
                &["-v", "--volume", "-e", "--env", "--add-host", "--dns"],
                Any,
            ),
            (&["--env-file"], File),
            (
                &[
                    "--name",
                    "-u",
                    "--user",
                    "-w",
                    "--workdir",
                    "--network",
                    "--net",
                    "--entrypoint",
                    "-h",
                    "--hostname",
                    "--cap-add",
                    "--cap-drop",
                    "--device",
                    "-l",
                    "--label",
                    "-m",
                    "--memory",
                    "--cpus",
                    "--mount",
                    "--platform",
                    "--restart",
                    "--security-opt",
                    "--ipc",
                    "--pid",
                    "--gpus",
                    "--shm-size",
                    "--tmpfs",
                    "--ulimit",
                    "-t",
                    "--tag",
                    "--build-arg",
                    "--format",
                    "--filter",
                    "--tail",
                    "-n",
                    "--since",
                ],
                Text,
            ),
        ],
        &[Text],
    ),
    habit(
        &["kubectl", "oc"],
        &[
            (&["-f", "--filename", "--kubeconfig"], File),
            (
                &[
                    "-n",
                    "--namespace",
                    "-c",
                    "--container",
                    "-o",
                    "--output",
                    "-l",
                    "--context",
                ],
                Text,
            ),
            (&["-s", "--server"], Url),
            (&["--token", "--password"], Password),
        ],
        &[Text],
    ),
    habit(
        &["git"],
        &[
            (&["-C"], Dir),
            (
                &["-c", "-m", "--message", "-b", "--author", "--format"],
                Text,
            ),
        ],
        &[Text, Any],
    ),
    habit(&["su"], &[(&["-s", "-c", "-g", "-G", "-w"], Text)], &[Text]),
    habit(&["sleep"], &[], &[Number]),
    habit(
        &["kill", "pkill", "killall", "pgrep"],
        &[(&["-s", "-u", "-n"], Text)],
        &[Text],
    ),
    habit(
        &["openssl"],
        &[
            (&["-connect", "-host", "-proxy", "-servername"], Host),
            (&["-port", "-accept"], Ports),
            (&["-in", "-key", "-cert", "-CAfile", "-inkey"], File),
            (&["-out", "-keyout"], NewFile),
            (&["-passin", "-passout", "-pass", "-k"], Password),
        ],
        &[Text],
    ),
];

/// What an option takes by its name alone, in a tool that nobody has told us
/// about. Only names that mean the same everywhere.
pub fn by_name(option: &str) -> Option<ValueKind> {
    let name = option.strip_prefix('-')?.trim_start_matches('-');
    Some(match name.to_ascii_lowercase().as_str() {
        "password" | "passwd" | "pass" | "passphrase" | "token" | "api-key" | "apikey"
        | "api-token" | "secret" => Password,
        "user" | "username" | "login" => User,
        "dc-ip" | "dc-host" | "rhost" | "rhosts" | "target-ip" | "domain" => Host,
        "url" => Url,
        "header" | "headers" => ValueKind::Header,
        "ports" => Ports,
        "hashes" | "nthash" | "nt-hash" => Hash,
        "out" | "output" | "outfile" | "output-file" => NewFile,
        _ => return None,
    })
}
