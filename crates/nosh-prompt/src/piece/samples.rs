//! What a piece says in the configurators is what it says in a shell, with
//! nothing in the settings but its name: a sample of something it never says
//! would be a promise.

use super::around::tests::{Folder, says_after};
use super::*;
use nosh_config::section::piece::Own;
use std::path::Path;

/// Where each one says its sample: the files there are, the folder one is in
/// and the variables. `@` is the folder of the test, which is also the home.
struct Where {
    piece: Piece,
    files: &'static [(&'static str, &'static str)],
    programs: &'static [&'static str],
    cwd: &'static str,
    vars: &'static [&'static str],
}

const fn at(
    piece: Piece,
    files: &'static [(&'static str, &'static str)],
    vars: &'static [&'static str],
) -> Where {
    Where {
        piece,
        files,
        programs: &[],
        cwd: "olmeca",
        vars,
    }
}

const fn made(
    piece: Piece,
    files: &'static [(&'static str, &'static str)],
    programs: &'static [&'static str],
    vars: &'static [&'static str],
) -> Where {
    Where {
        programs,
        ..at(piece, files, vars)
    }
}

const ALL: &[Where] = &[
    at(Piece::Arch, &[], &["CPUTYPE=x86_64"]),
    at(
        Piece::Aws,
        &[(".aws/config", "[profile olmeca-dev]\nregion = eu-west-1\n")],
        &["AWS_PROFILE=olmeca-dev"],
    ),
    at(
        Piece::Azure,
        &[(
            ".azure/azureProfile.json",
            r#"{"subscriptions": [{"id": "1", "name": "Olmeca Dev", "isDefault": true}]}"#,
        )],
        &[],
    ),
    at(
        Piece::Beanstalk,
        &[(
            "olmeca/.elasticbeanstalk/config.yml",
            "branch-defaults:\n  default:\n    environment: olmeca-env\n",
        )],
        &[],
    ),
    at(
        Piece::Dart,
        &[
            (
                "olmeca/pubspec.yaml",
                "name: olmeca\ndependencies:\n  flutter:\n    sdk: flutter\n",
            ),
            ("olmeca/.fvmrc", r#"{"flutter": "3.24.5"}"#),
        ],
        &[],
    ),
    at(Piece::Direnv, &[], &["DIRENV_DIR=-@/olmeca"]),
    at(
        Piece::Docker,
        &[(".docker/config.json", r#"{"currentContext": "lab"}"#)],
        &[],
    ),
    made(
        Piece::Dotnet,
        &[("olmeca/web.csproj", ""), ("dotnet/sdk/9.0.101/x", "")],
        &["dotnet/dotnet"],
        &["PATH=@/dotnet"],
    ),
    made(
        Piece::Elixir,
        &[
            ("olmeca/mix.exs", "elixir: \"~> 1.17\",\n"),
            ("elixir/VERSION", "1.17.3\n"),
        ],
        &["elixir/bin/elixir"],
        &["PATH=@/elixir/bin"],
    ),
    at(
        Piece::Gcloud,
        &[
            (".config/gcloud/active_config", "lab"),
            (
                ".config/gcloud/configurations/config_lab",
                "[core]\nproject = olmeca-lab\n",
            ),
        ],
        &[],
    ),
    made(
        Piece::Go,
        &[
            ("olmeca/go.mod", "module olmeca\n\ngo 1.21\n"),
            ("go/VERSION", "go1.23.4\n"),
        ],
        &["go/bin/go"],
        &["PATH=@/go/bin"],
    ),
    at(
        Piece::Googlecred,
        &[(
            "sa.json",
            r#"{"type": "service_account", "client_email": "deploy@olmeca-lab.iam.gserviceaccount.com"}"#,
        )],
        &["GOOGLE_APPLICATION_CREDENTIALS=~/sa.json"],
    ),
    at(
        Piece::Haskell,
        &[("olmeca/cabal.project", "with-compiler: ghc-9.4.8\n")],
        &[],
    ),
    at(
        Piece::Helm,
        &[("olmeca/Chart.yaml", "name: olmeca\nversion: 0.3.1\n")],
        &[],
    ),
    at(
        Piece::History,
        &[],
        &["_per_directory_history_is_global=false"],
    ),
    at(
        Piece::Identity,
        &[],
        &["USER=svc_web", "USERNAME=root", "DOMAIN=olmeca.htb"],
    ),
    made(
        Piece::Java,
        &[
            ("olmeca/pom.xml", ""),
            ("jdk/release", "JAVA_VERSION=\"21.0.5\"\n"),
        ],
        &["jdk/bin/java"],
        &["PATH=@/jdk/bin"],
    ),
    at(
        Piece::Jobs,
        &[],
        &["jobstates=running:-:10=running running:+:12=running"],
    ),
    at(
        Piece::Kube,
        &[(
            ".kube/config",
            "contexts:\n- context:\n    cluster: c\n    namespace: web\n  name: lab-admin\ncurrent-context: lab-admin\n",
        )],
        &[],
    ),
    made(
        Piece::Lua,
        &[
            ("olmeca/init.lua", ""),
            (
                "usr/include/lua.h",
                "#define LUA_VERSION_MAJOR\t\"5\"\n#define LUA_VERSION_MINOR\t\"4\"\n",
            ),
        ],
        &["usr/bin/lua"],
        &["PATH=@/usr/bin"],
    ),
    at(Piece::Nested, &[], &["YAZI_LEVEL=1"]),
    at(
        Piece::Node,
        &[
            ("olmeca/package.json", "{}"),
            ("olmeca/.nvmrc", "v22.3.0\n"),
        ],
        &[],
    ),
    at(
        Piece::Package,
        &[("olmeca/package.json", r#"{"version": "1.4.0"}"#)],
        &[],
    ),
    at(
        Piece::Perl,
        &[("olmeca/cpanfile", "")],
        &["PERLBREW_PERL=perl-5.40"],
    ),
    made(
        Piece::Php,
        &[
            ("olmeca/index.php", ""),
            (
                "usr/include/php/main/php_version.h",
                "#define PHP_VERSION \"8.3.14\"\n",
            ),
        ],
        &["usr/bin/php"],
        &["PATH=@/usr/bin"],
    ),
    at(
        Piece::Proxychains,
        &[("olmeca/lab.conf", "[ProxyList]\nsocks5 127.0.0.1 1080\n")],
        &["PROXYCHAINS_CONF_FILE=lab.conf"],
    ),
    at(Piece::Proxy, &[], &["http_proxy=http://127.0.0.1:8080"]),
    at(
        Piece::Python,
        &[("olmeca/.venv/pyvenv.cfg", "version = 3.13.1\n")],
        &["VIRTUAL_ENV=@/olmeca/.venv"],
    ),
    made(
        Piece::Ruby,
        &[("olmeca/Gemfile", "ruby '~> 3.2'\n")],
        &[".rbenv/versions/3.3.0/bin/ruby"],
        &["PATH=@/.rbenv/versions/3.3.0/bin"],
    ),
    at(
        Piece::Rust,
        &[
            ("olmeca/Cargo.toml", "[package]\n"),
            (
                "olmeca/rust-toolchain.toml",
                "[toolchain]\nchannel = \"1.83.0\"\n",
            ),
        ],
        &[],
    ),
    at(
        Piece::Scala,
        &[("olmeca/build.sbt", "scalaVersion := \"3.3.4\"\n")],
        &[],
    ),
    at(
        Piece::Task,
        &[
            (".taskrc", "data.location=~/task\n"),
            (
                "task/pending.data",
                "[description:\"a\" status:\"pending\"]\n[description:\"b\" status:\"pending\"]\n[description:\"c\" status:\"pending\"]\n[description:\"d\" status:\"pending\"]\n",
            ),
        ],
        &[],
    ),
    at(
        Piece::Terraform,
        &[
            ("olmeca/main.tf", ""),
            ("olmeca/.terraform/environment", "staging\n"),
        ],
        &[],
    ),
    at(
        Piece::Timew,
        &[(
            ".timewarrior/data/2026-12.data",
            "inc 20261227T180000Z # olmeca web\n",
        )],
        &[],
    ),
    at(
        Piece::Todo,
        &[("todo/todo.txt", "a\nb\nc\nd\ne\nf\ng\n")],
        &["TODO_DIR=@/todo"],
    ),
    at(Piece::Took, &[], &[]),
    at(Piece::Vcs, &[("olmeca/.hg/requires", "store\n")], &[]),
    at(Piece::Vi, &[], &["_nosh_p_mode=vicmd"]),
    at(
        Piece::Zig,
        &[(
            "olmeca/build.zig.zon",
            ".{\n    .minimum_zig_version = \"0.13.0\",\n}\n",
        )],
        &[],
    ),
];

/// The ones that ask this machine and not a folder: their own tests see that
/// they say their sample.
const OF_THE_MACHINE: &[Piece] = &[
    Piece::Android,
    Piece::Battery,
    Piece::Disk,
    Piece::Engagement,
    Piece::Ip,
    Piece::Listener,
    Piece::Load,
    Piece::Pulumi,
    Piece::Ram,
    Piece::Scope,
    Piece::Swap,
    Piece::Ticket,
    Piece::Time,
    Piece::Wifi,
];

#[test]
fn a_sample_is_what_the_shell_says() {
    for (name, piece) in PIECES {
        let kind = kind(*piece);
        if !matches!(kind.does, Does::Find(_)) || OF_THE_MACHINE.contains(piece) {
            continue;
        }
        if kind.waits_for_a_text() {
            continue;
        }
        let there = ALL.iter().find(|w| w.piece == *piece);
        let there = there.unwrap_or_else(|| panic!("{name}: where does it say its sample?"));
        let dir = Folder::new(&format!("sample-{name}"));
        dir.write("olmeca/x", "");
        for (file, text) in there.files {
            dir.write(file, text);
        }
        for program in there.programs {
            dir.program(program);
        }
        let root = dir.at("").display().to_string();
        let root = root.trim_end_matches('/');
        let mut vars = vec![format!("HOME={root}")];
        vars.extend(there.vars.iter().map(|var| var.replace('@', root)));
        let vars: Vec<&str> = vars.iter().map(String::as_str).collect();
        // Of a command that took as long as in the configurators.
        let said = says_after(*piece, &dir.at(there.cwd), &vars, &[], Some(252_000));
        let said = said.map(|said| (said.text, said.state));
        assert_eq!(said, Some((kind.sample.to_owned(), kind.sampled)), "{name}");
    }
}

/// One of its own says what it is told, and nothing until then.
#[test]
fn the_ones_that_are_told_what_to_say() {
    let mut config = Prompt::default();
    let mut count = 0;
    for (name, piece) in PIECES {
        if !lacks(&config, *piece) {
            continue;
        }
        count += 1;
        assert_eq!(told(&config, *piece), None);
        assert!(!samples().contains_key(piece), "{name}");
        let shell = |own: &[&str]| says_after(*piece, Path::new("/"), &[], own, None);
        assert_eq!(shell(&[]), None, "{name}");
        let mut own = Own::default();
        own.set("value", Some(" "));
        config.own.insert(*piece, own.clone());
        assert!(lacks(&config, *piece) && shell(&["value= "]).is_none());
        own.set("value", Some("cliente"));
        config.own.insert(*piece, own.clone());
        assert!(!lacks(&config, *piece));
        assert_eq!(told(&config, *piece), shell(&["value=cliente"]), "{name}");
        own.set("value", None);
        own.set("var", Some("CLIENT"));
        config.own.insert(*piece, own);
        assert_eq!(told(&config, *piece), Some(Said::new("$CLIENT")));
    }
    assert_eq!(count, 3);
}

/// Everything one reads is in Spanish, and in English for who asks for it.
/// These are names, or what everybody here calls it.
#[test]
fn each_language_has_its_own_words() {
    const NAMES: &[&str] = &[
        "Android",
        "AWS",
        "Azure",
        "Color",
        "direnv",
        "Docker",
        "Elastic Beanstalk",
        ".NET",
        "Elixir",
        "Engagement",
        "Google Cloud",
        "Go",
        "Haskell",
        "Helm",
        "Host",
        "Java",
        "Kubernetes",
        "Lua",
        "Namespace",
        "Node",
        "Perl",
        "PHP",
        "Proxy",
        "Proxychains",
        "Pulumi",
        "Python",
        "Ruby",
        "Rust",
        "Scala",
        "Swap",
        "Target",
        "Taskwarrior",
        "Terraform",
        "Ticket",
        "Timewarrior",
        "todo.txt",
        "Variable",
        "Wi-Fi",
        "Zig",
    ];
    /// The letters before a piece that are the name of a program, of a file or
    /// of a language, or short for the same word in both.
    const LETTERS: &[&str] = &[
        "aws", "az", "cred", "dart", "dk", "eb", "env", "ex", "gcp", "go", "helm", "hs", "ip",
        "java", "k8s", "krb", "lua", "net", "node", "php", "pl", "proxy", "pu", "py", "ram", "rb",
        "rs", "scala", "swap", "tf", "todo", "vpn", "wifi", "zig",
    ];
    for (name, piece) in PIECES {
        let kind = kind(*piece);
        let titles = kind.options.iter().map(|o| o.title);
        for [spanish, english] in titles.chain([kind.title, kind.word]) {
            let same = spanish == english && !spanish.is_empty();
            assert!(!same || NAMES.contains(&spanish), "{name}: {spanish}");
        }
        for charset in [Charset::Ascii, Charset::Unicode] {
            let [spanish, english] = [false, true].map(|e| kind.icon.of(charset, e));
            let letters = spanish.chars().any(|c| c.is_ascii_alphabetic());
            let same = letters && spanish == english;
            assert!(!same || LETTERS.contains(&spanish), "{name}: {spanish}");
        }
    }
}
