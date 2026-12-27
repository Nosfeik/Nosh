//! The app being tested: `com.example.app`, `com.example.app/.MainActivity`.

use super::{Mark, Subject};
use nosh_line::HOLE;

/// How the names of packages begin: a domain backwards.
const STARTS: &[&str] = &[
    "android", "androidx", "app", "ar", "au", "br", "ca", "cl", "cn", "co", "com", "de", "dev",
    "es", "eu", "fr", "gov", "in", "io", "it", "jp", "me", "mx", "net", "nl", "org", "pe", "pl",
    "ru", "uk", "us",
];

/// With these, two names are enough: `com.app`.
const TOOLS: &[&str] = &[
    "adb",
    "am",
    "apkeep",
    "dumpsys",
    "frida",
    "frida-ps",
    "frida-trace",
    "medusa",
    "monkey",
    "objection",
    "pidof",
    "pm",
    "run-as",
];

/// Endings of hosts: `io.target.htb` is one, however it begins.
const HOSTS: &[&str] = &[
    "com", "corp", "htb", "lan", "local", "net", "org", "thm", "vl",
];

/// Endings of files: `app.apk` is what goes in, not what comes out.
const FILES: &[&str] = &[
    "aab", "apk", "apks", "db", "dex", "ipa", "jar", "jpg", "js", "json", "log", "pcap", "png",
    "py", "sh", "so", "sql", "ts", "txt", "xapk", "xml", "yaml", "yml", "zip",
];

pub fn classify(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    let text = subject.text;
    if !text.contains('.') {
        return None;
    }
    let told = matches!(subject.kind, "package" | "component" | "process");
    let from = if text.starts_with("package:") { 8 } else { 0 };
    let end = text[from..]
        .find(['/', ':'])
        .map_or(text.len(), |at| from + at);
    let package = &text[from..end];
    let last = package.rsplit('.').next().unwrap_or_default();
    if FILES.contains(&last) {
        return None;
    }
    if package.len() > 200 || !(told || is_package(package, TOOLS.contains(&subject.tool))) {
        return None;
    }
    if told && !(package.contains('.') && names(package)) {
        return None;
    }
    // `com.example.app/.MainActivity`, `com.example.app:remote`
    let rest = &text[end..];
    if !rest.is_empty() && !names(rest.trim_start_matches(['/', ':']).trim_start_matches('.')) {
        return None;
    }
    let mut marks = Vec::new();
    if from > 0 {
        marks.push(Mark::new(0, from, "url.sign"));
    }
    marks.push(Mark::new(from, end, "package"));
    if end < text.len() {
        marks.push(Mark::new(end, end + 1, "url.sign"));
        marks.push(Mark::new(end + 1, text.len(), "url.path"));
    }
    Some(marks)
}

fn names(text: &str) -> bool {
    !text.is_empty()
        && text.split(['.', '$']).all(|label| {
            label.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_' || c == HOLE)
                && label
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == HOLE)
        })
}

fn is_package(text: &str, enough: bool) -> bool {
    let Some((first, rest)) = text.split_once('.') else {
        return false;
    };
    let last = rest.rsplit('.').next().unwrap_or_default();
    STARTS.binary_search(&first).is_ok()
        && names(text)
        && (enough || (rest.contains('.') && !HOSTS.contains(&last)))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_list_is_sorted() {
        assert!(super::STARTS.is_sorted());
    }
}
