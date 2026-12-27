//! Lua, of luaenv, asdf or the system, whose program is a link to `lua5.4`
//! nearly everywhere.

use super::around::language::{self, COST, Language, defined};
use super::{Does, Group, Icon, Kind, Tones};
use nosh_config::Token;

const LUA: Language = Language {
    tools: &["lua"],
    vars: &["LUAENV_VERSION", "ASDF_LUA_VERSION", "MISE_LUA_VERSION"],
    files: &[".lua-version"],
    project: &[".luarc.json", ".luacheckrc", "stylua.toml", "init.lua"],
    ends: &["lua", "rockspec"],
    program: "lua",
    own: |around, file| {
        let number = |text: &str| text.starts_with(|c: char| c.is_ascii_digit());
        let name = file.file_name()?.to_str()?.strip_prefix("lua")?;
        if number(name) {
            return Some(name.to_owned());
        }
        let text = around.read(&file.ancestors().nth(2)?.join("include/lua.h"))?;
        // From 5.4 on, the one with all of it is made of others.
        let part = |name: &str| defined(&text, name).filter(|v| number(v));
        Some(format!(
            "{}.{}",
            part("LUA_VERSION_MAJOR_N").or_else(|| part("LUA_VERSION_MAJOR"))?,
            part("LUA_VERSION_MINOR_N").or_else(|| part("LUA_VERSION_MINOR"))?
        ))
    },
    ..Language::NEW
};

pub const KIND: Kind = Kind {
    title: ["Lua", "Lua"],
    group: Group::Language,
    cost: COST,
    does: Does::Find(|around| language::find(around, &LUA)),
    icon: Icon::new("\u{e620}").plain("lua", "lua").needed(),
    tones: Tones::new(Token::Var),
    word: ["con", "with"],
    vars: LUA.vars,
    sample: "5.4",
    ..Kind::NEW
};

#[cfg(test)]
mod tests {
    use super::super::around::tests::Folder;
    use nosh_config::section::Piece;

    #[test]
    fn by_its_name_and_by_its_header() {
        let dir = Folder::new("lua");
        dir.write("app/init.lua", "");
        dir.program("bin/lua5.4");
        dir.link("bin/lua", "lua5.4");
        let text = |path: &str| dir.text(Piece::Lua, "app", &[path]);
        assert_eq!(text("PATH=@/bin").as_deref(), Some("5.4"));
        dir.program("usr/bin/lua");
        assert_eq!(text("PATH=@/usr/bin"), None, "nobody says it");
        let header = "#define LUA_VERSION_MAJOR\t\"5\"\n#define LUA_VERSION_MINOR\t\"3\"\n";
        dir.write("usr/include/lua.h", header);
        assert_eq!(text("PATH=@/usr/bin").as_deref(), Some("5.3"));
    }
}
