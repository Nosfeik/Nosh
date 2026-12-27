//! Times as a person reads them, in the local zone and with its offset:
//! `2026-12-26T19:40:41.123-06:00`.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A moment, in milliseconds since 1970.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Stamp(pub i64);

struct Parts {
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    second: i32,
    /// Minutes east of Greenwich.
    offset: i64,
}

impl Stamp {
    pub fn now() -> Self {
        let since = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        Self(i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
    }

    /// What zsh says in `$EPOCHREALTIME`; some places write the decimals after
    /// a comma.
    pub fn epoch(text: &str) -> Option<Self> {
        let seconds: f64 = text.trim().replace(',', ".").parse().ok()?;
        (seconds.is_finite() && (0.0..1e11).contains(&seconds))
            .then(|| Self((seconds * 1000.0).round() as i64))
    }

    fn parts(self) -> Parts {
        let seconds: libc::time_t = self.0.div_euclid(1000);
        // SAFETY: all zeros is a valid `tm`, and both pointers live through
        // the call.
        let tm = unsafe {
            let mut tm: libc::tm = std::mem::zeroed();
            libc::localtime_r(&raw const seconds, &raw mut tm);
            tm
        };
        Parts {
            year: tm.tm_year + 1900,
            month: tm.tm_mon + 1,
            day: tm.tm_mday,
            hour: tm.tm_hour,
            minute: tm.tm_min,
            second: tm.tm_sec,
            offset: tm.tm_gmtoff / 60,
        }
    }

    /// `2026-12-26T19:40:41.123-06:00`
    pub fn text(self) -> String {
        let p = self.parts();
        let sign = if p.offset < 0 { '-' } else { '+' };
        let offset = p.offset.abs();
        format!(
            "{}T{}.{:03}{sign}{:02}:{:02}",
            self.date(),
            self.clock(),
            self.0.rem_euclid(1000),
            offset / 60,
            offset % 60
        )
    }

    /// `2026-12-26`
    pub fn date(self) -> String {
        let p = self.parts();
        format!("{:04}-{:02}-{:02}", p.year, p.month, p.day)
    }

    /// `19:40:41`
    pub fn clock(self) -> String {
        let p = self.parts();
        format!("{:02}:{:02}:{:02}", p.hour, p.minute, p.second)
    }

    /// `-06:00`
    pub fn zone(self) -> String {
        let text = self.text();
        text[text.len() - 6..].to_owned()
    }

    /// The other way around of [`Self::text`]. What a person may have edited
    /// is taken too: a space for the `T`, no decimals, no offset (local).
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let date = text.get(..10)?;
        let rest = text.get(10..)?.trim_start_matches(['T', ' ']);
        let (clock, offset) = match rest.find(['+', '-', 'Z']) {
            Some(at) => (&rest[..at], Some(&rest[at..])),
            None => (rest, None),
        };
        let (clock, millis) = match clock.split_once('.') {
            Some((clock, decimals)) => (clock, format!("{decimals:0<3}").get(..3)?.parse().ok()?),
            None => (clock, 0),
        };
        let (year, month, day) = numbers(date, '-')?;
        let (hour, minute, second) = if clock.is_empty() {
            (0, 0, 0)
        } else if clock.matches(':').count() == 1 {
            numbers(&format!("{clock}:00"), ':')?
        } else {
            numbers(clock, ':')?
        };
        let good = (1..=12).contains(&month)
            && (1..=31).contains(&day)
            && (0..24).contains(&hour)
            && (0..60).contains(&minute)
            && (0..61).contains(&second)
            && (1970..9999).contains(&year);
        if !good {
            return None;
        }
        let utc = days(year, month, day) * 86400 + hour * 3600 + minute * 60 + second;
        let seconds = match offset {
            Some("Z") => utc,
            Some(offset) => {
                let sign = if offset.starts_with('-') { -1 } else { 1 };
                let (hours, minutes) = offset[1..].split_once(':')?;
                let offset = hours.parse::<i64>().ok()? * 60 + minutes.parse::<i64>().ok()?;
                utc - sign * offset * 60
            }
            None => local(year, month, day, hour, minute, second),
        };
        Some(Self(seconds * 1000 + millis))
    }

    /// What `--since` takes: a time of today (`14:30`), a day, a day and
    /// a time, or how long ago (`90m`, `2h`, `3d`).
    pub fn wanted(text: &str, now: Self) -> Option<Self> {
        let text = text.trim();
        if let Some((number, unit)) = text
            .char_indices()
            .last()
            .map(|(at, unit)| (&text[..at], unit))
            && let Ok(number) = number.parse::<i64>()
            && let Some(seconds) = [('s', 1), ('m', 60), ('h', 3600), ('d', 86400)]
                .iter()
                .find(|(u, _)| *u == unit)
                .map(|(_, s)| s)
        {
            return Some(Self(now.0 - number.checked_mul(seconds * 1000)?));
        }
        match text {
            "hoy" | "today" => return Self::parse(&now.date()),
            "ayer" | "yesterday" => return Self::parse(&Self(now.0 - 86_400_000).date()),
            _ => {}
        }
        if text.contains(':') && !text.contains('-') {
            let padded = if text.find(':') == Some(1) {
                format!("0{text}")
            } else {
                text.to_owned()
            };
            return Self::parse(&format!("{} {padded}", now.date()));
        }
        Self::parse(text)
    }
}

fn numbers(text: &str, sign: char) -> Option<(i64, i64, i64)> {
    let mut parts = text.split(sign).map(|p| p.parse::<i64>().ok());
    let found = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(found)
}

/// Days from 1970 to a date of the Gregorian calendar.
fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

fn local(year: i64, month: i64, day: i64, hour: i64, minute: i64, second: i64) -> i64 {
    let number = |n: i64| i32::try_from(n).unwrap_or(0);
    // SAFETY: all zeros is a valid `tm`, and `mktime` only reads and fixes the
    // one it is given.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        tm.tm_year = number(year - 1900);
        tm.tm_mon = number(month - 1);
        tm.tm_mday = number(day);
        tm.tm_hour = number(hour);
        tm.tm_min = number(minute);
        tm.tm_sec = number(second);
        tm.tm_isdst = -1;
        libc::mktime(&raw mut tm)
    }
}

/// `0.4s`, `42s`, `4m 12s`, `1h 03m`
pub fn took(time: Duration) -> String {
    let seconds = time.as_secs();
    match seconds {
        0..10 => format!("{:.1}s", time.as_secs_f64()),
        10..60 => format!("{seconds}s"),
        60..3600 => format!("{}m {:02}s", seconds / 60, seconds % 60),
        _ => format!("{}h {:02}m", seconds / 3600, seconds / 60 % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_is_written_and_read() {
        for text in ["1766800841.123", "86400000.5", "1782864000,5"] {
            let stamp = Stamp::epoch(text).unwrap();
            assert_eq!(Stamp::parse(&stamp.text()), Some(stamp), "{}", stamp.text());
        }
        assert_eq!(
            Stamp::epoch("1766800841.1234567").unwrap().0,
            1_766_800_841_123
        );
        assert_eq!(Stamp::epoch("nan"), None);
        assert_eq!(
            Stamp::parse("2026-12-26T19:40:41.120-06:00").unwrap().0,
            1_798_335_641_120
        );
        assert_eq!(
            Stamp::parse("2026-12-27T01:40:41Z"),
            Stamp::parse("2026-12-26 19:40:41-06:00")
        );
        assert_eq!(Stamp::parse("2026-13-01"), None);
        assert_eq!(Stamp::parse("hola"), None);
        // Without an offset it is the local time, whatever the zone is.
        let local = Stamp::parse("2026-07-01 10:20").unwrap();
        assert_eq!(
            (local.date().as_str(), local.clock().as_str()),
            ("2026-07-01", "10:20:00")
        );
    }

    #[test]
    fn since_when() {
        let now = Stamp::parse("2026-12-26 19:40:41").unwrap();
        let clock = |text| Stamp::wanted(text, now).map(|s| s.text()[..16].to_owned());
        assert_eq!(clock("14:30").as_deref(), Some("2026-12-26T14:30"));
        assert_eq!(clock("9:05").as_deref(), Some("2026-12-26T09:05"));
        assert_eq!(clock("2h").as_deref(), Some("2026-12-26T17:40"));
        assert_eq!(clock("2026-12-25").as_deref(), Some("2026-12-25T00:00"));
        assert_eq!(
            clock("2026-12-25 08:00").as_deref(),
            Some("2026-12-25T08:00")
        );
        assert_eq!(clock("ayer").as_deref(), Some("2026-12-25T00:00"));
        assert_eq!(clock("luego"), None);
        assert_eq!(clock(""), None);
    }

    #[test]
    fn how_long() {
        let said = [400, 42_000, 252_000, 3_780_000].map(|ms| took(Duration::from_millis(ms)));
        assert_eq!(said, ["0.4s", "42s", "4m 12s", "1h 03m"]);
    }
}
