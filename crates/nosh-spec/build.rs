//! Packs `specs/` into one file that goes inside the binary: names first,
//! then each tool in one piece, so that only the tools somebody types are ever
//! read from the disk. The other end is `src/pack.rs`.

use serde_json::Value as Json;
use std::collections::HashMap;
use std::error::Error;
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Tables whose entries are named by a flag's `table`.
const TABLES: &[&str] = &[
    "hashcat-modos",
    "john-formatos",
    "nmap-scripts",
    "sqlmap-tampers",
];

fn main() -> Result<()> {
    let specs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../specs");
    println!("cargo::rerun-if-changed={}", specs.display());
    println!("cargo::rerun-if-changed=build.rs");

    // The table of where each part starts goes first, filled at the end.
    let mut out = Pack {
        bytes: vec![0; 4 * 9],
        seen: HashMap::new(),
    };
    let mut starts = Vec::new();

    let kinds = read(&specs.join("tipos.json"))?;
    let kinds = array(&kinds, "kinds");
    let kind_names: Vec<&str> = kinds.iter().map(|k| text(k, "kind")).collect();
    starts.push(out.bytes.len());
    out.list(kinds, |out, kind| {
        out.text(text(kind, "kind"));
        out.text(text(kind, "group"));
        out.text(text(kind, "var"));
        out.text(text(kind, "path"));
        out.number(usize::from(flag(kind, "secret")));
        out.both(kind);
        Ok(())
    })?;

    let syntaxes = read(&specs.join("sintaxis.json"))?;
    let syntaxes = syntaxes["syntax"].as_object().ok_or("no syntax")?;
    let syntax_names: Vec<&str> = syntaxes.keys().map(String::as_str).collect();
    starts.push(out.bytes.len());
    out.list(&syntaxes.iter().collect::<Vec<_>>(), |out, (name, how)| {
        out.text(name);
        const BITS: &[&str] = &[
            "eq",
            "space",
            "short_glued",
            "short_eq",
            "cluster",
            "either_dash",
            "abbrev",
            "bool_eq",
            "interleave",
            "end",
            "scan_types",
        ];
        let bits = BITS.iter().enumerate().filter(|(_, b)| flag(how, b));
        out.number(bits.map(|(at, _)| 1 << at).sum());
        Ok(())
    })?;

    let mut files: Vec<PathBuf> = std::fs::read_dir(specs.join("tools"))?
        .map(|e| e.map(|e| e.path()))
        .collect::<std::io::Result<_>>()?;
    files.retain(|f| f.extension().is_some_and(|e| e == "json"));
    files.sort();
    let tools: Vec<Json> = files.iter().map(|f| read(f)).collect::<Result<_>>()?;

    let mut context = Context {
        kinds: &kind_names,
        syntaxes: &syntax_names,
        sets: Vec::new(),
    };
    let mut places = Vec::new();
    let mut names: Vec<(&str, usize)> = Vec::new();
    for (number, tool) in tools.iter().enumerate() {
        places.push(out.bytes.len());
        out.tool(tool, &mut context)
            .map_err(|e| format!("{}: {e}", files[number].display()))?;
        names.push((text(tool, "name"), number));
        names.extend(
            array(tool, "aliases")
                .iter()
                .filter_map(|a| Some((a.as_str()?, number))),
        );
    }
    names.sort_unstable();
    names.dedup_by_key(|n| n.0);

    starts.push(out.bytes.len());
    out.list(&places, |out, place| {
        out.number(*place);
        Ok(())
    })?;
    starts.push(out.bytes.len());
    out.list(&names, |out, (name, number)| {
        out.text(name);
        out.number(*number);
        Ok(())
    })?;

    // What a list of tools shows, without unpacking each of them.
    starts.push(out.bytes.len());
    out.list(&tools, |out, tool| {
        out.text(text(tool, "name"));
        out.text(text(tool, "category"));
        out.both(tool);
        Ok(())
    })?;

    starts.push(out.bytes.len());
    let templates: Vec<(&Json, &Json)> = tools
        .iter()
        .flat_map(|tool| array(tool, "templates").iter().map(move |t| (tool, t)))
        .collect();
    out.list(&templates, |out, (tool, template)| {
        out.text(text(tool, "name"));
        out.text(text(tool, "category"));
        out.text(text(template, "id"));
        out.strings(array(template, "tags"));
        out.both(template);
        out.text(text(template, "cmd"));
        Ok(())
    })?;

    let mut tables = Vec::new();
    for name in TABLES {
        let table = read(&specs.join("datos").join(format!("{name}.json")))?;
        tables.push((name, out.bytes.len()));
        out.list(array(&table, "values"), |out, value| {
            out.text(text(value, "v"));
            out.both(value);
            let tags = array(value, "tags").iter().filter_map(Json::as_str);
            let tags = tags.collect::<Vec<_>>().join(", ");
            out.text(if tags.is_empty() {
                text(value, "cat")
            } else {
                &tags
            });
            out.text(text(value, "words"));
            out.text(text(value, "sig"));
            out.number(
                usize::from(flag(value, "category")) | usize::from(flag(value, "deprecated")) << 1,
            );
            Ok(())
        })?;
    }
    starts.push(out.bytes.len());
    out.list(&tables, |out, (name, place)| {
        out.text(name);
        out.number(*place);
        Ok(())
    })?;

    let values = read(&specs.join("datos/valores.json"))?;
    let values: Vec<(&String, &Json)> = values["kinds"]
        .as_object()
        .ok_or("no kinds")?
        .iter()
        .collect();
    starts.push(out.bytes.len());
    out.list(&values, |out, (kind, choices)| {
        out.text(kind);
        out.choices(choices.as_array().map_or(&[], Vec::as_slice))
    })?;

    let lists = read(&specs.join("datos/wordlists.json"))?;
    starts.push(out.bytes.len());
    out.list(array(&lists, "roots"), |out, root| {
        out.text(text(root, "id"));
        out.both(root);
        out.strings(array(root, "dirs"));
        Ok(())
    })?;
    out.list(array(&lists, "purposes"), |out, purpose| {
        out.text(text(purpose, "purpose"));
        out.both(purpose);
        out.list(array(purpose, "lists"), |out, list| {
            out.text(text(list, "root"));
            out.text(text(list, "path"));
            out.text(text(list, "was"));
            out.number(usize::from(flag(list, "packed")));
            Ok(())
        })
    })?;

    for (at, start) in starts.iter().enumerate() {
        out.bytes[at * 4..at * 4 + 4].copy_from_slice(&u32::try_from(*start)?.to_le_bytes());
    }
    let to = PathBuf::from(std::env::var("OUT_DIR")?).join("specs.bin");
    std::fs::write(to, out.bytes)?;
    Ok(())
}

struct Context<'a> {
    kinds: &'a [&'a str],
    syntaxes: &'a [&'a str],
    /// The names of the sets of the tool at hand.
    sets: Vec<String>,
}

impl Context<'_> {
    fn kind(&self, value: &Json, key: &str) -> Result<usize> {
        self.kind_named(text(value, key))
    }

    fn kind_named(&self, name: &str) -> Result<usize> {
        position(self.kinds.iter().copied(), name)
    }
}

fn position<'a>(mut names: impl Iterator<Item = &'a str>, name: &str) -> Result<usize> {
    Ok(names
        .position(|n| n == name)
        .ok_or_else(|| format!("unknown: {name}"))?)
}

struct Pack {
    bytes: Vec<u8>,
    seen: HashMap<String, usize>,
}

impl Pack {
    fn number(&mut self, mut n: usize) {
        while n >= 0x80 {
            self.bytes.push((n & 0x7f) as u8 | 0x80);
            n >>= 7;
        }
        self.bytes.push(n as u8);
    }

    /// Its length and its bytes; or, when the same text is already somewhere,
    /// where that is.
    fn text(&mut self, s: &str) {
        if let Some(place) = self.seen.get(s).copied() {
            self.number(s.len() << 1 | 1);
            self.number(place);
            return;
        }
        self.number(s.len() << 1);
        if s.len() > 4 {
            self.seen.insert(s.to_owned(), self.bytes.len());
        }
        self.bytes.extend_from_slice(s.as_bytes());
    }

    fn both(&mut self, of: &Json) {
        self.text(text(of, "en"));
        self.text(text(of, "es"));
    }

    fn strings(&mut self, list: &[Json]) {
        self.number(list.len());
        for each in list {
            self.text(each.as_str().unwrap_or_default());
        }
    }

    fn list<T>(
        &mut self,
        list: &[T],
        mut each: impl FnMut(&mut Self, &T) -> Result<()>,
    ) -> Result<()> {
        self.number(list.len());
        for one in list {
            each(self, one)?;
        }
        Ok(())
    }

    fn choices(&mut self, list: &[Json]) -> Result<()> {
        self.list(list, |out, choice| {
            out.text(text(choice, "v"));
            out.both(choice);
            Ok(())
        })
    }

    fn tool(&mut self, tool: &Json, context: &mut Context<'_>) -> Result<()> {
        self.text(text(tool, "category"));
        self.strings(array(tool, "tags"));
        let syntax = position(context.syntaxes.iter().copied(), text(tool, "syntax"))?;
        self.number(syntax);
        let source = array(&tool["source"], "from");
        let bits = usize::from(flag(tool, "complete"))
            | usize::from(text(tool, "status") == "reviewed") << 1
            | usize::from(source.iter().any(|s| s == "parser")) << 2;
        self.number(bits);
        let sets: Vec<(&String, &Json)> = tool["sets"]
            .as_object()
            .map(|s| s.iter().collect())
            .unwrap_or_default();
        context.sets = sets.iter().map(|(name, _)| (*name).clone()).collect();
        self.list(&sets, |out, (_, flags)| {
            out.flags(flags.as_array().map_or(&[], Vec::as_slice), context)
        })?;
        self.command(tool, context)
    }

    fn command(&mut self, command: &Json, context: &Context<'_>) -> Result<()> {
        self.text(text(command, "name"));
        self.strings(array(command, "aliases"));
        self.both(command);
        self.list(array(command, "use"), |out, set| {
            let set = set.as_str().unwrap_or_default();
            out.number(position(context.sets.iter().map(String::as_str), set)?);
            Ok(())
        })?;
        self.flags(array(command, "flags"), context)?;
        self.list(array(command, "args"), |out, arg| {
            out.number(usize::from(flag(arg, "repeat")));
            out.both(arg);
            out.value(arg, context)
        })?;
        self.list(array(command, "commands"), |out, sub| {
            out.command(sub, context)
        })
    }

    fn flags(&mut self, flags: &[Json], context: &Context<'_>) -> Result<()> {
        self.list(flags, |out, each| {
            let value = &each["value"];
            let excludes = array(each, "excludes");
            let requires = array(each, "requires");
            let bits = usize::from(flag(each, "repeat"))
                | usize::from(flag(each, "global")) << 1
                | usize::from(flag(each, "required")) << 2
                | usize::from(flag(each, "deprecated")) << 3
                | usize::from(!value.is_null()) << 4
                | usize::from(!excludes.is_empty()) << 5
                | usize::from(!requires.is_empty()) << 6;
            out.number(bits);
            out.strings(array(each, "names"));
            out.both(each);
            out.text(text(each, "group"));
            if !excludes.is_empty() {
                out.strings(excludes);
            }
            if !requires.is_empty() {
                out.strings(requires);
            }
            if !value.is_null() {
                out.value(value, context)?;
            }
            Ok(())
        })
    }

    fn value(&mut self, value: &Json, context: &Context<'_>) -> Result<()> {
        const TEXTS: &[&str] = &["purpose", "name", "list", "default", "suffix", "table"];
        let nargs = match &value["nargs"] {
            Json::Null => 0,
            Json::Number(n) => 2 + n.as_u64().ok_or("nargs")?,
            Json::String(s) if s == "+" => 1,
            Json::String(s) if s == "*" => 2,
            other => return Err(format!("nargs: {other}").into()),
        };
        let sep = match text(value, "sep") {
            "" => 0,
            "=" => 1,
            "glued" => 2,
            "space" => 3,
            other => return Err(format!("sep: {other}").into()),
        };
        let or = array(value, "or");
        let choices = array(value, "choices");
        let limits = value["min"].is_number() || value["max"].is_number();
        let mut bits = sep
            | usize::from(flag(value, "optional")) << 2
            | usize::from(flag(value, "at_file")) << 3
            | usize::from(nargs > 0) << 4
            | usize::from(!or.is_empty()) << 5
            | usize::from(!choices.is_empty()) << 6
            | usize::from(limits) << 7;
        for (at, key) in TEXTS.iter().enumerate() {
            bits |= usize::from(!text(value, key).is_empty()) << (8 + at);
        }
        self.number(bits);
        self.number(context.kind(value, "kind")?);
        for key in TEXTS {
            if !text(value, key).is_empty() {
                self.text(text(value, key));
            }
        }
        if nargs > 0 {
            self.number(usize::try_from(nargs)?);
        }
        if !or.is_empty() {
            self.list(or, |out, kind| {
                out.number(context.kind_named(kind.as_str().unwrap_or_default())?);
                Ok(())
            })?;
        }
        if !choices.is_empty() {
            self.choices(choices)?;
        }
        if limits {
            for key in ["min", "max"] {
                let limit = value[key].as_f64().map(|n| n.to_string());
                self.text(&limit.unwrap_or_default());
            }
        }
        Ok(())
    }
}

fn read(path: &Path) -> Result<Json> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?)
}

fn text<'a>(of: &'a Json, key: &str) -> &'a str {
    of[key].as_str().unwrap_or_default()
}

fn array<'a>(of: &'a Json, key: &str) -> &'a [Json] {
    of[key].as_array().map_or(&[], Vec::as_slice)
}

fn flag(of: &Json, key: &str) -> bool {
    of[key].as_bool().unwrap_or(false)
}
