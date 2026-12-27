//! A phone on the USB with debugging on, or waiting in its bootloader. `/sys`
//! says it: `adb` is not asked. One over the network or an emulator is not
//! there.

use super::{Around, Cost, Does, Group, Icon, Kind, Said, State, Tones};
use nosh_config::Token;
use std::path::Path;
use std::time::Duration;

pub const KIND: Kind = Kind {
    title: ["Android", "Android"],
    group: Group::Work,
    cost: Cost::Slow {
        trust: Duration::from_secs(2),
    },
    does: Does::Find(find),
    icon: Icon::new("\u{f17b}").plain("▯", ""),
    tones: Tones::new(Token::Path),
    turn: 12,
    row: Some(12),
    word: ["con", "with"],
    sample: "Pixel 8",
    ..Kind::NEW
};

fn find(_: &Around) -> Option<Said> {
    say(&attached(Path::new("/sys/bus/usb/devices")))
}

#[derive(Debug, PartialEq, Eq)]
struct Phone {
    name: String,
    /// It has not started Android.
    bootloader: bool,
}

fn say(phones: &[Phone]) -> Option<Said> {
    let first = phones.first()?;
    let mut text = crate::text::middle(&first.name, 20);
    if first.bootloader {
        text += " fastboot";
    }
    if phones.len() > 1 {
        text += &format!(" +{}", phones.len() - 1);
    }
    let state = if first.bootloader {
        State::Attention
    } else {
        State::Normal
    };
    Some(Said::new(text).state(state))
}

/// The devices with the interface `adb` or `fastboot` talk to: of the vendor
/// (`ff`), subclass `42`, and protocol `01` or `03`.
fn attached(devices: &Path) -> Vec<Phone> {
    let mut phones = Vec::new();
    let read = |file: &Path| {
        let text = std::fs::read_to_string(file).ok()?;
        Some(text.trim().to_owned()).filter(|t| !t.is_empty())
    };
    let mut names: Vec<_> = std::fs::read_dir(devices)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort_unstable();
    for name in names {
        // `1-2:1.1` is an interface of the device `1-2`.
        let Some((device, _)) = name.split_once(':') else {
            continue;
        };
        let of = |file: &str| read(&devices.join(&name).join(file));
        let is = |file, value| of(file).is_some_and(|text| text == value);
        if !is("bInterfaceClass", "ff") || !is("bInterfaceSubClass", "42") {
            continue;
        }
        let bootloader = match of("bInterfaceProtocol").as_deref() {
            Some("01") => false,
            Some("03") => true,
            _ => continue,
        };
        let product = read(&devices.join(device).join("product"));
        phones.push(Phone {
            name: product.unwrap_or_else(|| "android".to_owned()),
            bootloader,
        });
    }
    phones
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_kernel_sees() {
        let root = std::env::temp_dir().join(format!("nosh-usb-{}", std::process::id()));
        let interface = |name: &str, all: [&str; 3]| {
            let folder = root.join(name);
            std::fs::create_dir_all(&folder).unwrap();
            for (file, value) in ["Class", "SubClass", "Protocol"].iter().zip(all) {
                std::fs::write(
                    folder.join(format!("bInterface{file}")),
                    format!("{value}\n"),
                )
                .unwrap();
            }
        };
        assert_eq!(attached(&root), []);
        interface("1-1:1.0", ["03", "01", "01"]);
        interface("1-2:1.0", ["06", "01", "01"]);
        assert_eq!(attached(&root), []);
        interface("1-2:1.1", ["ff", "42", "01"]);
        std::fs::create_dir_all(root.join("1-2")).unwrap();
        std::fs::write(root.join("1-2/product"), "Pixel 8\n").unwrap();
        let said = say(&attached(&root)).unwrap();
        assert_eq!((said.text.as_str(), said.state), ("Pixel 8", State::Normal));
        interface("1-0:1.0", ["ff", "42", "03"]);
        let said = say(&attached(&root)).unwrap();
        assert_eq!(
            (said.text.as_str(), said.state),
            ("android fastboot +1", State::Attention)
        );
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(say(&attached(&root)), None);
    }
}
