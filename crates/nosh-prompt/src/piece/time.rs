//! The time of day. zsh writes it by itself each time it draws the prompt, so
//! with Enter it is the hour the command started. What zsh has no way to say
//! in the same width in every language (am and pm) and the date, the daemon
//! writes it: then it is the hour of the prompt.

use super::{Around, Does, Group, Icon, Kind, Opt, Said, Takes, Tones};
use crate::text::Clock;
use nosh_config::Token;
use std::time::{SystemTime, UNIX_EPOCH};

pub const KIND: Kind = Kind {
    title: ["Hora", "Time"],
    group: Group::System,
    does: Does::Find(find),
    icon: Icon::new("\u{f017}").plain("◷", ""),
    tones: Tones::new(Token::Dim),
    turn: 5,
    row: Some(5),
    word: ["a las", "at"],
    options: &[
        Opt::new(
            "hours",
            ["Reloj", "Clock"],
            Takes::Names(&["24", "12"]),
            "24",
        ),
        Opt::new("half", ["am y pm", "am and pm"], Takes::Flag, "false"),
        Opt::new("seconds", ["Segundos", "Seconds"], Takes::Flag, "false"),
        Opt::new(
            "date",
            ["Fecha", "Date"],
            Takes::Names(&["none", "dd/mm", "mm/dd", "yyyy-mm-dd"]),
            "none",
        ),
    ],
    sample: "14:32",
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    let twelve = around.option("hours") == "12";
    let seconds = around.on("seconds");
    let half = twelve && around.on("half");
    let date = around.option("date");
    if !half && date == "none" {
        return Some(Said::clock(match (twelve, seconds) {
            (true, false) => Clock::Half,
            (true, true) => Clock::HalfSeconds,
            (false, false) => Clock::Day,
            (false, true) => Clock::DaySeconds,
        }));
    }
    let now = Moment::now()?;
    let time = now.time(twelve, seconds, half);
    Some(match now.date(date) {
        Some(date) => Said::new(format!("{date} {time}")).short(time),
        None => Said::new(time),
    })
}

struct Moment {
    /// Year, month and day.
    date: [i32; 3],
    /// Hour, minute and second.
    time: [i32; 3],
}

impl Moment {
    fn now() -> Option<Self> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
        let now = libc::time_t::try_from(now.as_secs()).ok()?;
        // SAFETY: zeros are a valid `tm`; both pointers live through the call,
        // and nobody in the daemon changes the variables of the process.
        let at = unsafe {
            // Someone on a trip changes the zone with the daemon running.
            libc::tzset();
            let mut at: libc::tm = std::mem::zeroed();
            if libc::localtime_r(&raw const now, &raw mut at).is_null() {
                return None;
            }
            at
        };
        Some(Self {
            date: [at.tm_year + 1900, at.tm_mon + 1, at.tm_mday],
            time: [at.tm_hour, at.tm_min, at.tm_sec],
        })
    }

    /// Always as wide, whatever the hour.
    fn time(&self, twelve: bool, seconds: bool, half: bool) -> String {
        let [hour, minute, second] = self.time;
        let shown = match (twelve, hour % 12) {
            (false, _) => hour,
            (true, 0) => 12,
            (true, hour) => hour,
        };
        let mut text = format!("{shown:02}:{minute:02}");
        if seconds {
            text.push_str(&format!(":{second:02}"));
        }
        if half {
            text.push_str(if hour < 12 { " am" } else { " pm" });
        }
        text
    }

    fn date(&self, order: &str) -> Option<String> {
        let [year, month, day] = self.date;
        match order {
            "dd/mm" => Some(format!("{day:02}/{month:02}")),
            "mm/dd" => Some(format!("{month:02}/{day:02}")),
            "yyyy-mm-dd" => Some(format!("{year}-{month:02}-{day:02}")),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::says;
    use super::*;
    use nosh_config::section::Piece;
    use std::path::Path;

    #[test]
    fn as_one_reads_the_clock() {
        for (own, clock) in [
            (&[][..], Clock::Day),
            (&["hours=12"], Clock::Half),
            (&["hours=12", "seconds=true"], Clock::HalfSeconds),
            (&["hours=13", "seconds=true"], Clock::DaySeconds),
            // There is no am in twenty four hours.
            (&["half=true"], Clock::Day),
        ] {
            let said = says(Piece::Time, Path::new("/"), &[], own);
            assert_eq!(said, Some(Said::clock(clock)), "{own:?}");
        }
    }

    #[test]
    fn am_and_pm_are_as_wide_at_any_hour() {
        let at = |hour| Moment {
            date: [2026, 3, 9],
            time: [hour, 5, 7],
        };
        for (hour, text) in [
            (0, "12:05 am"),
            (9, "09:05 am"),
            (12, "12:05 pm"),
            (14, "02:05 pm"),
        ] {
            assert_eq!(at(hour).time(true, false, true), text);
        }
        assert_eq!(at(14).time(false, true, false), "14:05:07");
        for (order, text) in [
            ("none", None),
            ("dd/mm", Some("09/03")),
            ("mm/dd", Some("03/09")),
            ("yyyy-mm-dd", Some("2026-03-09")),
        ] {
            assert_eq!(at(0).date(order).as_deref(), text);
        }
    }

    #[test]
    fn the_date_goes_first_when_there_is_no_room() {
        let own = ["hours=12", "half=true", "date=yyyy-mm-dd"];
        let said = says(Piece::Time, Path::new("/"), &[], &own).unwrap();
        assert_eq!((said.clock, said.text.len()), (None, 19));
        assert!(said.text.ends_with(said.short.as_deref().unwrap()));
    }
}
