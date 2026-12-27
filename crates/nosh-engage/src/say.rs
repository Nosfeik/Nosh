//! What is said to the person, in the language of nosh.

use nosh_spec::Lang;

pub fn say(spanish: &'static str, english: &'static str) -> &'static str {
    Lang::chosen().say(spanish, english)
}
