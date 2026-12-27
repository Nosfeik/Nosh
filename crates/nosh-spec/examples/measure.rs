//! What the specs cost: `cargo run --release -p nosh-spec --example measure`.

use nosh_spec::{Reader, find, names, size, templates};
use std::time::Instant;

fn main() {
    println!("in the binary: {} KiB", size() / 1024);
    let before = memory();
    let start = Instant::now();
    let nmap = find("nmap");
    println!(
        "index and nmap: {:?}, {} KiB",
        start.elapsed(),
        memory() - before
    );
    for name in ["curl", "pypykatz", "gobuster", "hashcat"] {
        let start = Instant::now();
        let tool = find(name);
        println!("{name}: {:?} {}", start.elapsed(), tool.is_some());
    }
    if let Some(nmap) = nmap {
        let start = Instant::now();
        for _ in 0..1000 {
            let mut reader = Reader::new(nmap);
            for word in ["-p", "80,443", "-sCV", "--nope", "--min-rate", "500", "x"] {
                std::hint::black_box(reader.word(word));
            }
        }
        println!("a line of 7 words: {:?}", start.elapsed() / 1000);
    }
    println!("those five tools: {} KiB", memory() - before);
    let start = Instant::now();
    let count = names().filter_map(find).count();
    println!(
        "all {count} names: {:?}, {} KiB",
        start.elapsed(),
        memory() - before
    );
    let start = Instant::now();
    println!("{} templates: {:?}", templates().len(), start.elapsed());
}

/// Resident memory, in KiB.
fn memory() -> usize {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|l| l.split_whitespace().next()?.parse().ok())
        .unwrap_or(0)
}
