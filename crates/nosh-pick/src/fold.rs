//! Letters without their case and their accents.

/// The letter without its accent: `á` and `Á` give `a` and `A`.
pub fn plain(c: char) -> char {
    if c.is_ascii() {
        return c;
    }
    const FROM: &str =
        "áàâäãåāăąéèêëēĕėęěíìîïĩīĭįóòôöõøōŏőúùûüũūŭůűųñńņňçćĉċčýÿŷśŝşšźżžğĝġģłĺļľŕŗřťţďđ";
    const TO: &str =
        "aaaaaaaaaeeeeeeeeeiiiiiiiiooooooooouuuuuuuuuunnnncccccyyysssszzzggggllllrrrttdd";
    let small = c.to_lowercase().next().unwrap_or(c);
    let found = FROM
        .chars()
        .zip(TO.chars())
        .find(|(from, _)| *from == small);
    match found {
        Some((_, to)) if small == c => to,
        Some((_, to)) => to.to_ascii_uppercase(),
        None => c,
    }
}

/// In small letters unless `case`; the accents stay.
pub fn fold(c: char, case: bool) -> char {
    if case {
        c
    } else if c.is_ascii() {
        c.to_ascii_lowercase()
    } else {
        c.to_lowercase().next().unwrap_or(c)
    }
}

/// Whether what was typed (already in small letters unless `case`) is `c`.
pub fn same(typed: char, c: char, case: bool) -> bool {
    let c = fold(c, case);
    typed == c || (typed.is_ascii() && !c.is_ascii() && typed == plain(c))
}

/// Which letters a text has, a bit each, to tell at a glance that a word
/// cannot be in it.
pub fn letters(text: &str) -> u32 {
    let mut found = 0;
    if text.is_ascii() {
        for b in text.bytes() {
            found |= bit(b);
        }
    } else {
        for c in text.chars() {
            found |= u8::try_from(plain(c)).map_or(0, bit);
        }
    }
    found
}

fn bit(b: u8) -> u32 {
    match b {
        b'a'..=b'z' => 1 << (b - b'a'),
        b'A'..=b'Z' => 1 << (b - b'A'),
        b'0'..=b'9' => 1 << 26,
        b'/' => 1 << 27,
        b'-' | b'_' => 1 << 28,
        b'.' => 1 << 29,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accents_are_only_asked_of_who_has_them() {
        for (typed, c, case, want) in [
            ('n', 'ñ', false, true),
            ('n', 'Ñ', false, true),
            ('ñ', 'n', false, false),
            ('ñ', 'Ñ', false, true),
            ('A', 'Á', true, true),
            ('a', 'Á', true, false),
            ('a', 'a', false, true),
            ('u', 'ü', false, true),
            ('x', '日', false, false),
        ] {
            assert_eq!(same(typed, c, case), want, "{typed} {c} {case}");
        }
        assert_eq!(letters("Ñu-1"), letters("nu_9"));
        assert_eq!(letters("contraseña") & letters("n"), letters("n"));
    }
}
