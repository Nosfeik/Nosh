use nosh_line::{Aliases, Item, ItemKind, Op, Options, Part, PartKind, Role, Script, parse_with};

pub fn read(line: &str) -> Script {
    parse_with(line, Options::default(), &nosh_line::NoAliases)
}

pub fn read_with(line: &str, aliases: &dyn Aliases) -> Script {
    parse_with(line, Options::default(), aliases)
}

/// Every item as `role:text`, one letter or two for the role.
pub fn roles(line: &str) -> String {
    show(line, &read(line))
}

pub fn show(line: &str, script: &Script) -> String {
    script
        .items
        .iter()
        .map(|item| format!("{}:{}", tag(item), item.span.of(line).replace('\n', "⏎")))
        .collect::<Vec<_>>()
        .join(" ")
}

fn tag(item: &Item) -> &'static str {
    match (&item.kind, item.role) {
        (_, Role::Stray) => "stray",
        (ItemKind::Comment, _) => "#",
        (ItemKind::HereDoc { closed: true, .. }, _) => "doc",
        (ItemKind::HereDoc { closed: false, .. }, _) => "doc?",
        (ItemKind::Arith { closed: true, .. }, _) => "math",
        (ItemKind::Arith { closed: false, .. }, _) => "math?",
        (ItemKind::Redirect(_), _) => "r",
        (ItemKind::Op(op), _) => match op {
            Op::End => "end",
            Op::CaseEnd => "cend",
            Op::Pipe | Op::PipeAll => "pipe",
            Op::And | Op::Or => "op",
            Op::Background => "bg",
            Op::Open => "(",
            Op::Close => ")",
        },
        (ItemKind::Word(_), role) => match role {
            Role::Command => "cmd",
            Role::Prefix => "pre",
            Role::PrefixArg => "parg",
            Role::Arg => "arg",
            Role::Assign => "set",
            Role::Element => "el",
            Role::Reserved => "kw",
            Role::RedirectTarget => "to",
            Role::HereTag => "tag",
            Role::HereString => "str",
            Role::LoopVar => "var",
            Role::LoopWord => "each",
            Role::CaseWord => "case",
            Role::CasePattern => "pat",
            Role::FunctionName => "fn",
            Role::Condition => "if",
            Role::Count => "n",
            Role::Operator | Role::Plain | Role::Stray => "?",
        },
    }
}

/// The parts of the only word of a line, as `kind(text)`.
pub fn parts(line: &str) -> String {
    let script = read(line);
    let word = script.items.iter().find_map(Item::word).expect("a word");
    show_parts(line, &word.parts)
}

pub fn show_parts(line: &str, parts: &[Part]) -> String {
    parts
        .iter()
        .map(|part| {
            let text = part.span.of(line);
            match &part.kind {
                PartKind::Literal => text.to_owned(),
                PartKind::Escape => format!("esc({text})"),
                PartKind::Single { closed } => format!("sq{}({text})", open(*closed)),
                PartKind::Dollar { closed } => format!("dq$({text}){}", open(*closed)),
                PartKind::Double { parts, closed } => {
                    format!("dq{}[{}]", open(*closed), show_parts(line, parts))
                }
                PartKind::Param {
                    name,
                    closed,
                    inner,
                    ..
                } => {
                    let inner = show_parts(line, inner);
                    let inner = if inner.is_empty() {
                        inner
                    } else {
                        format!(" {inner}")
                    };
                    format!("var{}({}{inner})", open(*closed), name.of(line))
                }
                PartKind::Subst { script, closed, .. } => {
                    format!("sub{}<{}>", open(*closed), show(line, script))
                }
                PartKind::Arith { closed, inner } => {
                    format!("math{}({})", open(*closed), show_parts(line, inner))
                }
                PartKind::Glob => format!("glob({text})"),
                PartKind::Tilde => format!("tilde({text})"),
                PartKind::Brace => format!("brace({text})"),
                PartKind::History => format!("hist({text})"),
            }
        })
        .collect::<Vec<_>>()
        .join("·")
}

fn open(closed: bool) -> &'static str {
    if closed { "" } else { "?" }
}
