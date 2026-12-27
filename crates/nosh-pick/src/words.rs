//! The few words the picker says, and how it writes numbers and dates.

use nosh_spec::Lang;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn lang() -> Lang {
    Lang::chosen()
}

pub fn say(es: &'static str, en: &'static str) -> &'static str {
    lang().say(es, en)
}

/// `1,234,567`
pub fn count(number: u64) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (at, c) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// `980B`, `24K`, `1.3M`, `133M`
pub fn size(bytes: u64) -> String {
    let mut value = bytes as f64;
    for unit in ["B", "K", "M", "G", "T"] {
        if value < 999.5 || unit == "T" {
            return if unit == "B" || value >= 9.95 {
                format!("{value:.0}{unit}")
            } else {
                format!("{value:.1}{unit}")
            };
        }
        value /= 1024.0;
    }
    String::new()
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

/// When something was, as short as it can be said: `14:32` today, `ayer`,
/// `12 dic` this year, `dic 2025` before.
pub fn date(when: i64, now: i64) -> String {
    let (Some(then), Some(today)) = (local(when), local(now)) else {
        return String::new();
    };
    const MONTHS: [(&str, &str); 12] = [
        ("ene", "Jan"),
        ("feb", "Feb"),
        ("mar", "Mar"),
        ("abr", "Apr"),
        ("may", "May"),
        ("jun", "Jun"),
        ("jul", "Jul"),
        ("ago", "Aug"),
        ("sep", "Sep"),
        ("oct", "Oct"),
        ("nov", "Nov"),
        ("dic", "Dec"),
    ];
    let month = MONTHS[usize::try_from(then.tm_mon).unwrap_or(0).min(11)];
    let month = say(month.0, month.1);
    let yesterday = local(now - 86_400);
    let same = |day: &libc::tm| (day.tm_year, day.tm_yday) == (then.tm_year, then.tm_yday);
    if same(&today) {
        format!("{:02}:{:02}", then.tm_hour, then.tm_min)
    } else if yesterday.as_ref().is_some_and(same) {
        say("ayer", "yesterday").to_owned()
    } else if then.tm_year == today.tm_year {
        format!("{} {month}", then.tm_mday)
    } else {
        format!("{month} {}", then.tm_year + 1900)
    }
}

/// All of it: `12 dic 2026 14:32`.
pub fn moment(when: i64) -> String {
    let Some(then) = local(when) else {
        return String::new();
    };
    // Said from far away, `date` gives the month and the year.
    let far = date(when, when + 400 * 86_400);
    format!(
        "{} {far} {:02}:{:02}",
        then.tm_mday, then.tm_hour, then.tm_min
    )
}

fn local(when: i64) -> Option<libc::tm> {
    // SAFETY: all zeros is a tm; localtime_r fills it or says it could not.
    let mut out: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: both pointers are to something alive.
    let done = unsafe { libc::localtime_r(&raw const when, &raw mut out) };
    (!done.is_null()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_easy_to_read() {
        for (number, want) in [
            (0, "0"),
            (999, "999"),
            (1000, "1,000"),
            (14_344_391, "14,344,391"),
        ] {
            assert_eq!(count(number), want);
        }
        for (bytes, want) in [
            (0, "0B"),
            (999, "999B"),
            (1024, "1.0K"),
            (25_000, "24K"),
            (1_363_149, "1.3M"),
            (139_921_507, "133M"),
        ] {
            assert_eq!(size(bytes), want);
        }
    }

    #[test]
    fn dates_say_only_what_is_needed() {
        // Noon, so that the zone of whoever runs this does not matter much.
        let noon = 1_798_200_000;
        assert!(date(noon, noon + 60).contains(':'));
        assert_eq!(date(noon, noon + 86_400), "ayer");
        assert_eq!(date(noon - 40 * 86_400, noon).split(' ').count(), 2);
        assert!(date(noon - 800 * 86_400, noon).ends_with("2024"));
        assert_eq!(moment(noon).split(' ').count(), 4);
    }
}
