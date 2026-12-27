//! What nosh knows of each tool's options.
//!
//! The data is `specs/` (one file per tool, see `docs/SPECS.md`), packed into
//! the binary by `build.rs` and unpacked tool by tool when somebody asks.
//!
//! - [`find`]: the spec of a command.
//! - [`Reader`]: reads the words of a command one by one and says what each
//!   is: a sub-command, a flag, its value, an argument.
//! - [`Oracle`]: the questions of the highlighter, answered by [`Specs`], and
//!   by [`Builtin`] for the few tools that have no spec yet.
//! - [`table`], [`suggestions`], [`wordlists`], [`templates`]: what can be
//!   offered for a value, and whole lines with holes.

mod builtin;
mod oracle;
mod pack;
mod read;
mod store;
mod template;
mod tool;
pub mod wordlists;

pub use builtin::Builtin;
pub use oracle::Specs;
pub use pack::size;
pub use read::{FlagValue, HOLE, Next, Piece, Reader, Seen, What};
pub use store::{Entry, Summary, find, names, suggestions, summaries, table};
pub use template::{Hole, Piece as TemplatePiece, Template, fold, search, template, templates};
pub use tool::{Arg, Choice, Command, Flag, Kind, Lang, Sep, Syntax, Text, Tool, Value, Words};

/// What a value is, so that it can be painted, checked and completed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ValueKind {
    /// Nothing is known: it is told apart by its shape.
    Any,
    Text,
    Number,
    /// `80`, `1-1000`, `22,80,443`, `-`
    Ports,
    /// A host, an address, a network, or a list of them.
    Host,
    Url,
    /// A file that has to exist.
    File,
    /// A file that will be written.
    NewFile,
    Dir,
    Wordlist,
    User,
    Password,
    Hash,
    /// `Name: value`
    Header,
    /// Another command line.
    Command,
}

impl ValueKind {
    /// What a `kind` of the specs (`specs/tipos.json`) is for the painter: many
    /// of them only differ for the completion. `None` for a name nobody knows.
    pub fn named(kind: &str) -> Option<Self> {
        Some(match kind {
            "target" | "host" | "ip" | "cidr" | "hostport" | "domain" | "lhost" | "resolver"
            | "dc" | "mac" | "email" => Self::Host,
            "url" | "proxy" => Self::Url,
            "port" | "ports" | "lport" => Self::Ports,
            "user" => Self::User,
            "password" | "aeskey" | "token" | "credential" | "cookie" => Self::Password,
            "nthash" | "hash" => Self::Hash,
            "wordlist" | "userlist" | "passlist" => Self::Wordlist,
            "file" | "targetlist" | "hashfile" | "rules" | "request" | "config" | "script"
            | "keyfile" | "cert" | "ticket" | "apk" | "pcap" | "binary" => Self::File,
            "outfile" | "outdir" => Self::NewFile,
            "dir" => Self::Dir,
            "header" => Self::Header,
            "int" | "float" | "ranges" | "duration" | "size" | "status" | "channel" => Self::Number,
            "command" | "command_line" => Self::Command,
            // Its shape tells what it is.
            "identity" | "unc" => Self::Any,
            "interface" | "asn" | "essid" | "spn" | "sid" | "dn" | "ldap_filter" | "group"
            | "computer" | "remote_path" | "share" | "method" | "user_agent" | "body" | "param"
            | "url_path" | "extensions" | "bool" | "date" | "enum" | "tags" | "module"
            | "payload" | "cve" | "device" | "package" | "component" | "process" | "mask"
            | "charset" | "regex" | "filter" | "format" | "sql" | "db" | "json" | "keyvalue"
            | "region" | "profile" | "bucket" | "id" | "text" => Self::Text,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionInfo {
    /// What it takes; `None` for a switch.
    pub value: Option<ValueKind>,
    /// The value can be stuck to it, as in `-p80`.
    pub attached: bool,
}

/// What an option turned out to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Known {
    Yes(OptionInfo),
    /// The tool is known, and it has no such option.
    No,
    /// Nothing can be said.
    Maybe,
}

pub trait Oracle: Send + Sync {
    /// About `option` (`-p`, `--proxy`) of `tool`, after the words `before`
    /// it (`nxc smb`: the options depend on the subcommand).
    fn option(&self, tool: &str, before: &[&str], option: &str) -> Known;

    /// What the argument number `index` of `tool` is, options aside.
    fn argument(&self, tool: &str, index: usize) -> ValueKind;

    /// Something that reads the whole command word by word, which knows much
    /// more than the two above. `None` for a tool without a spec.
    fn reader(&self, tool: &str) -> Option<Reader> {
        let _ = tool;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_the_specs_is_known() {
        // The table comes with the specs, when they are in the repository.
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../specs/tipos.json");
        let Ok(table) = std::fs::read_to_string(path) else {
            return;
        };
        for line in table.lines() {
            let kind = line
                .split_once("{\"kind\": \"")
                .and_then(|(_, rest)| rest.split('"').next());
            if let Some(kind) = kind {
                assert!(ValueKind::named(kind).is_some(), "{kind}");
            }
        }
    }
}
