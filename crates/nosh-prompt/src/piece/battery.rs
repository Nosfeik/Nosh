//! What is left of the battery, while the machine runs on it; with `show =
//! "always"`, also when it is plugged.

use super::{Around, Cost, Does, Group, Icon, Kind, Opt, Said, State, Takes, Tones};
use nosh_config::Token;
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

pub const KIND: Kind = Kind {
    title: ["Batería", "Battery"],
    group: Group::System,
    // The kernel asks the battery itself, and some take milliseconds.
    cost: Cost::Slow {
        trust: Duration::from_secs(30),
    },
    does: Does::Find(find),
    icon: FULL,
    tones: Tones::new(Token::Dim),
    turn: 7,
    row: Some(7),
    options: &[
        Opt::new("low", ["Baja (%)", "Low (%)"], Takes::Number(100), "20"),
        Opt::new(
            "critical",
            ["Grave (%)", "Critical (%)"],
            Takes::Number(100),
            "10",
        ),
        Opt::new("left", ["Tiempo", "Time left"], Takes::Flag, "false"),
    ],
    sample: "100%",
    ..Kind::NEW
};

const fn icon(nerd: &'static str, nerd2: &'static str) -> Icon {
    Icon::new(nerd)
        .before(nerd2)
        .called(["pila", "bat"])
        .needed()
}

const FULL: Icon = icon("\u{f0079}", "\u{f578}");
const CHARGING: Icon = icon("\u{f0084}", "\u{f583}");
/// From nearly nothing to nine tenths.
const LEVELS: [Icon; 10] = [
    icon("\u{f008e}", "\u{f58d}"),
    icon("\u{f007a}", "\u{f579}"),
    icon("\u{f007b}", "\u{f57a}"),
    icon("\u{f007c}", "\u{f57b}"),
    icon("\u{f007d}", "\u{f57c}"),
    icon("\u{f007e}", "\u{f57d}"),
    icon("\u{f007f}", "\u{f57e}"),
    icon("\u{f0080}", "\u{f57f}"),
    icon("\u{f0081}", "\u{f580}"),
    icon("\u{f0082}", "\u{f581}"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flow {
    Out,
    In,
    /// Plugged, and as full as it is wanted.
    Still,
}

/// All the batteries of the machine as if they were one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Charge {
    percent: u32,
    flow: Flow,
    /// Until it is empty, or full.
    minutes: Option<u32>,
}

fn find(around: &Around) -> Option<Said> {
    say(around, read(Path::new("/sys/class/power_supply"))?)
}

fn say(around: &Around, charge: Charge) -> Option<Said> {
    let Charge { percent, flow, .. } = charge;
    if flow != Flow::Out && !around.always() {
        return None;
    }
    let state = if flow == Flow::In {
        State::Normal
    } else if percent <= around.number("critical") {
        State::Wrong
    } else if percent <= around.number("low") {
        State::Attention
    } else {
        State::Normal
    };
    let short = format!("{percent}%");
    let left = charge.minutes.filter(|_| around.on("left"));
    let mut said = match left {
        Some(all) => Said::new(format!("{short} {}:{:02}", all / 60, all % 60)).short(short),
        None => Said::new(short),
    };
    said.icon = Some(match flow {
        Flow::In => CHARGING,
        _ => LEVELS.get(percent as usize / 10).copied().unwrap_or(FULL),
    });
    Some(said.state(state))
}

fn read(folder: &Path) -> Option<Charge> {
    let all = std::fs::read_dir(folder).ok()?.flatten();
    let texts = all.filter_map(|one| std::fs::read_to_string(one.path().join("uevent")).ok());
    together(&texts.collect::<Vec<_>>())
}

/// Out of the `uevent` of each source of power.
fn together(sources: &[String]) -> Option<Charge> {
    let (mut now, mut full, mut speed) = (0.0, 0.0, 0.0);
    let (mut percents, mut count) = (0, 0);
    let mut flow = Flow::Still;
    let mut alike = true;
    let mut kind = None;
    for text in sources {
        let keys: HashMap<&str, &str> = text
            .lines()
            .filter_map(|line| line.strip_prefix("POWER_SUPPLY_")?.split_once('='))
            .collect();
        let get = |name: &str| keys.get(name).copied().unwrap_or_default();
        // A mouse has a battery too.
        if get("TYPE") != "Battery" || get("SCOPE") == "Device" || get("PRESENT") == "0" {
            continue;
        }
        let Ok(percent) = get("CAPACITY").parse::<u32>() else {
            continue;
        };
        count += 1;
        percents += percent.min(100);
        match get("STATUS") {
            "Discharging" => flow = Flow::Out,
            "Charging" if flow == Flow::Still => flow = Flow::In,
            _ => {}
        }
        let number = |name: &str| get(name).parse::<f64>().unwrap_or(0.0).abs();
        // Some count what is in it, others only the current.
        let (unit, per) = if keys.contains_key("ENERGY_NOW") {
            ("ENERGY", "POWER_NOW")
        } else {
            ("CHARGE", "CURRENT_NOW")
        };
        alike &= *kind.get_or_insert(unit) == unit && number(&format!("{unit}_FULL")) > 0.0;
        now += number(&format!("{unit}_NOW"));
        full += number(&format!("{unit}_FULL"));
        speed += number(per);
    }
    if count == 0 {
        return None;
    }
    // One alone says its own percent; two of different size have to be added.
    let percent = if count > 1 && alike {
        (now / full * 100.0).round() as u32
    } else {
        percents / count
    };
    let rest = match flow {
        Flow::Out => now,
        Flow::In => full - now,
        Flow::Still => 0.0,
    };
    let minutes = (alike && speed > 0.0 && rest > 0.0).then(|| (rest / speed * 60.0) as u32);
    Some(Charge {
        percent: percent.min(100),
        flow,
        // With nearly no current it would be days.
        minutes: minutes.filter(|m| *m < 100 * 60),
    })
}

#[cfg(test)]
mod tests {
    use super::super::load::tests::around;
    use super::*;
    use nosh_config::section::Piece;

    fn battery(status: &str, percent: u32, more: &str) -> String {
        format!(
            "POWER_SUPPLY_TYPE=Battery\nPOWER_SUPPLY_STATUS={status}\nPOWER_SUPPLY_PRESENT=1\n\
             POWER_SUPPLY_CAPACITY={percent}\n{more}"
        )
    }

    #[test]
    fn all_of_them_as_one() {
        let plug = "POWER_SUPPLY_TYPE=Mains\nPOWER_SUPPLY_ONLINE=0\n".to_owned();
        let mouse = battery("Discharging", 5, "POWER_SUPPLY_SCOPE=Device\n");
        assert_eq!(together(&[plug.clone(), mouse.clone()]), None);
        let current = "POWER_SUPPLY_CHARGE_FULL=5000000\nPOWER_SUPPLY_CHARGE_NOW=3200000\n\
            POWER_SUPPLY_CURRENT_NOW=1600000\n";
        let one = battery("Discharging", 64, current);
        let charge = Charge {
            percent: 64,
            flow: Flow::Out,
            minutes: Some(120),
        };
        assert_eq!(together(&[plug, mouse, one]), Some(charge));
        let energy = |now: u32, full: u32| {
            format!(
                "POWER_SUPPLY_ENERGY_NOW={now}\nPOWER_SUPPLY_ENERGY_FULL={full}\nPOWER_SUPPLY_POWER_NOW=10\n"
            )
        };
        let two = [
            battery("Charging", 100, &energy(20, 20)),
            battery("Charging", 50, &energy(40, 80)),
        ];
        let charge = Charge {
            percent: 60,
            flow: Flow::In,
            minutes: Some(120),
        };
        assert_eq!(together(&two), Some(charge));
        let still = together(&[battery("Not charging", 80, "")]).unwrap();
        assert_eq!((still.flow, still.minutes), (Flow::Still, None));
    }

    #[test]
    fn while_it_runs_on_it() {
        let says = |percent, flow, own: &[(&str, &str)]| {
            let minutes = Some(221);
            let charge = Charge {
                percent,
                flow,
                minutes,
            };
            say(&around(Piece::Battery, own), charge).map(|s| (s.text, s.state))
        };
        let is = |text: &str, state| Some((text.to_owned(), state));
        assert_eq!(says(64, Flow::Out, &[]), is("64%", State::Normal));
        assert_eq!(says(100, Flow::Out, &[]), is(KIND.sample, KIND.sampled));
        assert_eq!(says(20, Flow::Out, &[]), is("20%", State::Attention));
        assert_eq!(says(7, Flow::Out, &[]), is("7%", State::Wrong));
        assert_eq!(says(80, Flow::Still, &[]), None);
        let always = ("show", "always");
        assert_eq!(says(7, Flow::In, &[always]), is("7%", State::Normal));
        assert_eq!(says(100, Flow::Still, &[always]), is("100%", State::Normal));
        assert_eq!(
            says(64, Flow::Out, &[("left", "true")]),
            is("64% 3:41", State::Normal)
        );
    }
}
