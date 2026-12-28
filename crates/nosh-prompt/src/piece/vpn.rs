//! The address the target sees, which is the one of the tunnel, or that the
//! tunnel this target needs went away.

use super::{Does, Group, Icon, Kind, Opt, State, Takes, Tones};
use crate::draw::{MINE, Pen, QUIET, Room, Spot, WRONG};
use crate::facts::Tunnel;
use crate::text::Text;
use nosh_config::Token;
use nosh_config::section::Piece;

pub const KIND: Kind = Kind {
    title: ["IP de la VPN", "VPN address"],
    group: Group::Work,
    does: Does::Draw(draw),
    icon: Icon::new("\u{f0582}").before("\u{fa81}").plain("", "vpn"),
    tones: Tones::new(Token::Mine).fill(Token::Option),
    turn: 10,
    row: Some(10),
    stays: 70,
    word: ["desde", "from"],
    options: &[Opt::new(
        "fallen",
        ["Avisar si se cae", "Say when it falls"],
        Takes::Flag,
        "true",
    )],
    ..Kind::NEW
};

fn draw(pen: &Pen<'_>, room: Room) -> (State, Text) {
    let quiet = pen.config.of(Piece::Vpn).and_then(|own| own.get("fallen")) == Some("false");
    let (state, ink, text) = match &pen.facts.tunnel {
        Tunnel::Up(address) => (State::Normal, MINE, address.clone()),
        Tunnel::Down(name) if pen.fallen() && !quiet => {
            (State::Wrong, WRONG, format!("{} {name}", pen.cross()))
        }
        _ => return (State::Normal, Text::default()),
    };
    let icon = if beside_the_folder(pen, room) {
        KIND.icon.needed()
    } else {
        KIND.icon
    };
    // The letters in the place of a drawing are not to be read first.
    let drawing = pen.pictures() && pen.iconic(true);
    let quiet = state == State::Normal && !drawing;
    let mut line = pen.icon(Piece::Vpn, icon, if quiet { QUIET } else { ink });
    line.add(pen.text(&text, ink));
    if state == State::Normal && pen.facts.tunnels > 0 && !room.short {
        line.add(pen.text(&format!(" +{}", pen.facts.tunnels), QUIET));
    }
    (state, line)
}

/// Next to a path of the same blue, or in a line that has the address of the
/// target too, only a drawing (or `vpn`, where there are none) says that this
/// one is mine. Where somebody has put it by hand it says the same in any
/// side: a piece that is taken to another place does not change.
fn beside_the_folder(pen: &Pen<'_>, room: Room) -> bool {
    matches!(room.spot, Spot::Before(_)) || pen.config.side(Piece::Vpn).is_some()
}

#[cfg(test)]
mod tests {
    use crate::facts::{Canvas, Facts, Folder, Part, Tunnel};
    use crate::{Drawn, draw};
    use nosh_config::section::Layout;
    use nosh_config::section::shape::{LAYOUT, Rows};
    use nosh_config::{Config, Depth, File, Mode, Theme};
    use std::path::Path;

    const LEFT: &str = "\
left = [\"machine\", \"dir\", \"vpn\", \"git\"]
right = [\"result\", \"target\"]
";

    fn facts(tunnel: Tunnel) -> Facts {
        let part = |name: &str| Part {
            name: name.to_owned(),
            short: None,
            anchor: true,
        };
        Facts {
            folder: Folder {
                parts: vec![part("~"), part("olmeca")],
                ..Folder::default()
            },
            tunnel,
            target: Some("10.10.11.42".to_owned()),
            ..Facts::default()
        }
    }

    fn up() -> Tunnel {
        Tunnel::Up("10.10.14.7".to_owned())
    }

    fn drawn(layout: Layout, own: &str, facts: &Facts, canvas: &Canvas) -> Drawn {
        let file = File::of(Path::new("/nowhere/config.toml"), &format!("{LEFT}{own}")).unwrap();
        assert_eq!(file.problems(), []);
        let mut config: Config = file.config().clone();
        config.prompt.layout = layout;
        let theme = Theme::new(&config, Mode::Dark, Depth::True);
        draw(facts, &config, &theme, canvas)
    }

    /// The line it is in: over the command, under it, or its own.
    fn line(layout: Layout, own: &str, facts: &Facts, canvas: &Canvas) -> String {
        let drawn = drawn(layout, own, facts, canvas);
        let row = drawn.above.or(drawn.below);
        row.unwrap_or(drawn.left).plain()
    }

    #[test]
    fn at_the_left_it_follows_the_folder_in_every_layout() {
        let canvas = Canvas::default();
        for (name, layout) in LAYOUT {
            let with = line(*layout, "", &facts(up()), &canvas);
            let folder = with
                .find("olmeca")
                .unwrap_or_else(|| panic!("{name}: {with}"));
            let mine = with
                .find("10.10.14.7")
                .unwrap_or_else(|| panic!("{name}: {with}"));
            assert!(folder < mine, "{name}: {with}");
            // Something between the two tells what it is.
            let between = &with[folder + "olmeca".len()..mine];
            assert!(!between.trim().is_empty(), "{name}: {with}");
            if layout.shape().rows != Rows::One {
                let theirs = with.find("10.10.11.42").unwrap();
                assert!(mine < theirs, "{name}: {with}");
            }
            let without = line(*layout, "", &facts(Tunnel::None), &canvas);
            assert!(!without.contains("10.10.14.7"), "{name}: {without}");
            let fallen = line(
                *layout,
                "",
                &facts(Tunnel::Down("tun0".to_owned())),
                &canvas,
            );
            assert!(fallen.contains("× tun0"), "{name}: {fallen}");
        }
    }

    #[test]
    fn how_many_more_there_are() {
        let two = Facts {
            tunnels: 1,
            ..facts(up())
        };
        for (name, layout) in LAYOUT {
            let line = line(*layout, "", &two, &Canvas::default());
            assert!(line.contains("10.10.14.7 +1"), "{name}: {line}");
        }
    }

    #[test]
    fn the_fall_is_told_in_little_room_too() {
        let narrow = Canvas {
            columns: 46,
            ..Canvas::default()
        };
        for (name, layout) in LAYOUT {
            let up = line(*layout, "", &facts(up()), &narrow);
            assert!(!up.contains("10.10.14.7"), "{name}: {up}");
            let fallen = line(
                *layout,
                "",
                &facts(Tunnel::Down("tun0".to_owned())),
                &narrow,
            );
            assert!(fallen.contains("× tun0"), "{name}: {fallen}");
        }
    }

    #[test]
    fn without_drawings_it_says_what_it_is() {
        let canvas = Canvas {
            pictures: false,
            ..Canvas::default()
        };
        for (name, layout) in LAYOUT {
            let line = line(*layout, "", &facts(up()), &canvas);
            assert!(line.contains("vpn 10.10.14.7"), "{name}: {line}");
        }
    }

    #[test]
    fn the_fall_can_be_kept_quiet() {
        let down = facts(Tunnel::Down("tun0".to_owned()));
        let own = "[piece.vpn]\nfallen = false\n";
        let line = line(Layout::Classic, own, &down, &Canvas::default());
        assert!(!line.contains("tun0"), "{line}");
    }

    #[test]
    fn the_folder_gives_way_before_it_does() {
        let long = |tunnel| {
            let mut facts = facts(tunnel);
            let names = ["~", "olmeca", "exploits", "webapp", "deserializacion"];
            let part = |name: &&str| Part {
                name: (*name).to_owned(),
                short: Some(name.chars().take(1).collect()),
                anchor: *name == "deserializacion",
            };
            facts.folder.parts = names.iter().map(part).collect();
            facts
        };
        let at = |columns| {
            let canvas = Canvas {
                columns,
                ..Canvas::default()
            };
            line(Layout::Classic, "", &long(up()), &canvas)
        };
        assert!(at(120).contains("exploits/webapp") && at(120).contains("10.10.14.7"));
        assert!(!at(70).contains("exploits/webapp") && at(70).contains("10.10.14.7"));
        assert!(at(46).contains("deserializacion") && !at(46).contains("10.10.14.7"));
    }
}
