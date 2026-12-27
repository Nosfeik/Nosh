//! What the specs do not have: tools without one, forms of their own.

/// How an option of these tools carries a secret.
pub struct Extra {
    pub tools: &'static [&'static str],
    /// The next word.
    pub next: &'static [&'static str],
    /// The rest of the same word: `-pSecret`, `/p:Secret`.
    pub glued: &'static [&'static str],
    /// The next word is `user:password`, `user%password` or `user,password`.
    pub pair: &'static [&'static str],
    /// The next word is a hash, or the rest of the same word.
    pub hash: &'static [&'static str],
}

const NONE: Extra = Extra {
    tools: &[],
    next: &[],
    glued: &[],
    pair: &[],
    hash: &[],
};

const TOOLS: &[Extra] = &[
    Extra {
        tools: &[
            "mysql",
            "mariadb",
            "mysqldump",
            "mysqladmin",
            "mysqlshow",
            "mysqlimport",
        ],
        glued: &["-p", "--password="],
        ..NONE
    },
    Extra {
        tools: &["hydra", "medusa", "ncrack", "patator", "crowbar"],
        next: &["-p", "--pass"],
        ..NONE
    },
    Extra {
        tools: &[
            "ldapsearch",
            "ldapadd",
            "ldapmodify",
            "ldapdelete",
            "ldapwhoami",
            "ldappasswd",
        ],
        next: &["-w"],
        ..NONE
    },
    Extra {
        tools: &["steghide", "stegseek"],
        next: &["-p"],
        ..NONE
    },
    Extra {
        tools: &["7z", "7za", "7zr", "7zz"],
        glued: &["-p"],
        ..NONE
    },
    Extra {
        tools: &["rar", "unrar"],
        glued: &["-hp", "-p"],
        ..NONE
    },
    Extra {
        tools: &["zip", "unzip", "zipcloak", "fcrackzip"],
        next: &["-P", "--password"],
        ..NONE
    },
    Extra {
        tools: &["openssl", "apksigner", "age"],
        next: &["-k", "-K"],
        glued: &["pass:"],
        ..NONE
    },
    Extra {
        tools: &[
            "xfreerdp",
            "xfreerdp3",
            "wlfreerdp",
            "sdl-freerdp3",
            "remmina",
        ],
        glued: &["/p:", "/password:", "/gp:"],
        hash: &["/pth:"],
        ..NONE
    },
    Extra {
        tools: &["rdesktop"],
        next: &["-p"],
        ..NONE
    },
    Extra {
        tools: &[
            "mongo",
            "mongosh",
            "mongodump",
            "mongorestore",
            "mongoexport",
        ],
        next: &["-p"],
        glued: &["-p"],
        ..NONE
    },
    Extra {
        tools: &["sqlcmd", "sqsh", "bcp", "mssql-cli"],
        next: &["-P"],
        ..NONE
    },
    Extra {
        tools: &["redis-cli"],
        next: &["-a", "--pass"],
        ..NONE
    },
    Extra {
        tools: &["ssh-keygen"],
        next: &["-N", "-P"],
        ..NONE
    },
    Extra {
        tools: &["keytool", "jarsigner"],
        next: &[
            "-storepass",
            "-keypass",
            "-srcstorepass",
            "-deststorepass",
            "-destkeypass",
        ],
        ..NONE
    },
    Extra {
        tools: &["lftp", "ncftp"],
        pair: &["-u"],
        ..NONE
    },
    Extra {
        tools: &[
            "winexe",
            "smbcacls",
            "smbcquotas",
            "net",
            "pth-winexe",
            "wmic",
            "pth-wmic",
        ],
        pair: &["-U", "--user"],
        ..NONE
    },
    Extra {
        tools: &["http", "https", "xh", "httpie"],
        pair: &["-a", "--auth"],
        ..NONE
    },
    Extra {
        tools: &["kerbrute"],
        next: &["-p"],
        ..NONE
    },
];

pub fn find(tool: &str) -> Option<&'static Extra> {
    TOOLS.iter().find(|t| t.tools.contains(&tool))
}

/// Where the command is that this one runs with the rest of its words.
pub fn runs_another(tool: &str, args: &[&str]) -> Option<usize> {
    let skip = match tool {
        "nosh" if args.starts_with(&["log", "keep"]) => 2,
        "keep" => 0,
        "uv" | "pipx" | "poetry" | "rye" | "pdm" if args.first() == Some(&"run") => 1,
        "npx" | "bunx" | "uvx" => 0,
        // The script is the tool; with an option before, it is something else.
        "python" | "python2" | "python3" | "ruby" | "perl" | "node" | "php" | "bash" | "sh"
        | "zsh"
            if args.first().is_some_and(|a| !a.starts_with('-')) =>
        {
            0
        }
        _ => return None,
    };
    let at = skip + usize::from(args.get(skip) == Some(&"--"));
    (at < args.len()).then_some(at)
}

/// Tools that take `name value` in two words: `aws configure set
/// aws_secret_access_key x`, `nmcli ... password x`, `set SMBPass x`.
pub fn takes_pairs(tool: &str) -> bool {
    matches!(
        tool,
        "aws" | "nmcli" | "npm" | "pip" | "gcloud" | "kubectl" | "az" | "set" | "setg" | "SET"
    )
}

/// Tools whose long hexadecimal and random-looking words are names of things.
pub fn has_names_of_its_own(tool: &str) -> bool {
    matches!(
        tool,
        "git"
            | "docker"
            | "podman"
            | "nix"
            | "nix-store"
            | "cargo"
            | "kubectl"
            | "journalctl"
            | "sha256sum"
            | "sha1sum"
            | "md5sum"
            | "sha512sum"
            | "systemctl"
            | "pacman"
            | "yay"
            | "flatpak"
            | "lsblk"
            | "mount"
            | "cd"
            | "ls"
            | "cat"
            | "vim"
            | "nvim"
            | "less"
    )
}

/// Tools that are given hashes to work with.
pub fn cracks(tool: &str) -> bool {
    matches!(
        tool,
        "hashcat" | "john" | "hashid" | "nth" | "name-that-hash" | "hash-identifier" | "haiti"
    )
}

/// Tools that run the text they are given as a command line.
pub fn runs_text(tool: &str) -> bool {
    matches!(
        tool,
        "bash"
            | "sh"
            | "zsh"
            | "dash"
            | "ksh"
            | "ash"
            | "fish"
            | "ssh"
            | "su"
            | "eval"
            | "tmux"
            | "screen"
            | "watch"
            | "sshpass"
            | "docker"
            | "podman"
            | "kubectl"
            | "msfconsole"
            | "script"
            | "adb"
            | "xargs"
            | "parallel"
            | "nxc"
            | "netexec"
            | "crackmapexec"
    )
}
