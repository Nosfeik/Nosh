//! The specs behind the questions of [`Oracle`].

use crate::{Builtin, Known, OptionInfo, Oracle, Reader, Seen, Sep, Tool, ValueKind, What, find};

pub struct Specs;

impl Specs {
    /// Also `secretsdump` for `secretsdump.py`. Not those whose spec is as good
    /// as none, which would hide what [`Builtin`] knows.
    fn tool(name: &str) -> Option<&'static Tool> {
        find(name)
            .or_else(|| find(&format!("{name}.py")))
            .filter(|tool| !tool.hollow())
    }
}

impl Oracle for Specs {
    fn option(&self, tool: &str, before: &[&str], option: &str) -> Known {
        let known = self.reader(tool).map_or(Known::Maybe, |mut reader| {
            for word in before {
                reader.word(word);
            }
            known(&reader, option)
        });
        match known {
            Known::Maybe => Builtin.option(tool, before, option),
            known => known,
        }
    }

    fn argument(&self, tool: &str, index: usize) -> ValueKind {
        let Some(tool) = Self::tool(tool) else {
            return Builtin.argument(tool, index);
        };
        let args = &tool.command.args;
        args.get(index)
            .or_else(|| args.last().filter(|a| a.repeat))
            .map_or(ValueKind::Any, |a| a.value.kind.paint())
    }

    fn reader(&self, tool: &str) -> Option<Reader> {
        Self::tool(tool).map(Reader::new)
    }
}

fn known(reader: &Reader, option: &str) -> Known {
    let Seen::Flags(pieces) = reader.look(option) else {
        return Known::Maybe;
    };
    if let [piece] = pieces.as_slice() {
        return match piece.what {
            What::Flag(flag) => Known::Yes(OptionInfo {
                value: flag.value.as_ref().map(|v| v.kind.paint()),
                attached: flag.value.as_ref().is_some_and(|v| {
                    v.sep == Sep::Glued
                        || (v.sep == Sep::Syntax
                            && reader.tool().syntax.short_glued
                            && option.len() == 2)
                }),
            }),
            What::Unknown => Known::No,
            _ => Known::Maybe,
        };
    }
    // `-sCV`: several switches in one word.
    if pieces.iter().all(|p| matches!(p.what, What::Flag(_))) {
        return Known::Yes(OptionInfo {
            value: None,
            attached: false,
        });
    }
    Known::Maybe
}
