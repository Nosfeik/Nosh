//! Colors and the arithmetic of the design: how far two are, how to bring one
//! closer to the background.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl From<u32> for Rgb {
    fn from(hex: u32) -> Self {
        let [_, r, g, b] = hex.to_be_bytes();
        Self { r, g, b }
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

fn linear(value: u8) -> f64 {
    let v = f64::from(value) / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn gamma(value: f64) -> u8 {
    let v = value.clamp(0.0, 1.0);
    let v = if v <= 0.003_130_8 {
        12.92 * v
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (255.0 * v).round() as u8
}

/// A color as lightness, chroma and hue, where equal steps look equal.
#[derive(Debug, Clone, Copy)]
pub struct Oklch {
    pub l: f64,
    pub c: f64,
    /// Degrees.
    pub h: f64,
}

impl Oklch {
    /// The color in sRGB. When there is none so vivid, chroma gives way, not
    /// the hue.
    pub fn rgb(self) -> Rgb {
        let mut c = self.c;
        loop {
            let (a, b) = (c * self.h.to_radians().cos(), c * self.h.to_radians().sin());
            let l = (self.l + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
            let m = (self.l - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
            let s = (self.l - 0.089_484_177_5 * a - 1.291_485_548_0 * b).powi(3);
            let mix = [
                4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
                -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
                -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701_0 * s,
            ];
            let fits = mix.iter().all(|v| (-0.0005..=1.0005).contains(v));
            if fits || c <= 0.002 {
                let [r, g, b] = mix.map(gamma);
                return Rgb { r, g, b };
            }
            c -= 0.004;
        }
    }
}

impl Rgb {
    /// `#rrggbb` or `#rgb`.
    pub fn parse(text: &str) -> Option<Self> {
        let hex = text.strip_prefix('#')?;
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let value = u32::from_str_radix(hex, 16).ok()?;
        match hex.len() {
            6 => Some(Self::from(value)),
            3 => {
                let wide = |shift: u32| ((value >> shift & 0xf) * 17) as u8;
                Some(Self {
                    r: wide(8),
                    g: wide(4),
                    b: wide(0),
                })
            }
            _ => None,
        }
    }

    pub fn oklch(self) -> Oklch {
        let (r, g, b) = (linear(self.r), linear(self.g), linear(self.b));
        let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
        let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
        let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
        let a = 1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s;
        let b = 0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s;
        Oklch {
            l: 0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
            c: a.hypot(b),
            h: b.atan2(a).to_degrees().rem_euclid(360.0),
        }
    }

    /// `share` (0 to 1) of this color over another.
    pub fn over(self, other: Self, share: f64) -> Self {
        let mix =
            |a: u8, b: u8| (f64::from(a) * share + f64::from(b) * (1.0 - share)).round() as u8;
        Self {
            r: mix(self.r, other.r),
            g: mix(self.g, other.g),
            b: mix(self.b, other.b),
        }
    }

    /// 1 to 21, as the accessibility guides count it.
    pub fn contrast(self, other: Self) -> f64 {
        let light = |c: Self| 0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b);
        let (a, b) = (light(self), light(other));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// This color, closer to the background until its contrast is `goal`.
    pub fn faded(self, background: Self, goal: f64) -> Self {
        let mut share = 1.0;
        while share > 0.05 && self.over(background, share).contrast(background) > goal {
            share -= 0.01;
        }
        self.over(background, share)
    }

    /// The closest of the 240 fixed colors of a 256-color terminal.
    pub(crate) fn index(self) -> u8 {
        const STEPS: [i32; 6] = [0, 95, 135, 175, 215, 255];
        let near = |v: u8| {
            (0..6usize)
                .min_by_key(|i| (STEPS[*i] - i32::from(v)).abs())
                .unwrap_or(0)
        };
        let far = |r: i32, g: i32, b: i32| {
            let d = |a: i32, b: u8| (a - i32::from(b)).pow(2);
            d(r, self.r) * 2 + d(g, self.g) * 4 + d(b, self.b) * 3
        };
        let (r, g, b) = (near(self.r), near(self.g), near(self.b));
        let cube = far(STEPS[r], STEPS[g], STEPS[b]);
        let average = (i32::from(self.r) + i32::from(self.g) + i32::from(self.b)) / 3;
        let step = ((average - 8 + 5) / 10).clamp(0, 23);
        let gray = 8 + step * 10;
        if far(gray, gray, gray) < cube {
            232 + step as u8
        } else {
            (16 + 36 * r + 6 * g + b) as u8
        }
    }

    /// The closest of the first sixteen, by hue: what their exact tone is,
    /// only the terminal knows.
    pub(crate) fn ansi(self) -> u8 {
        let (r, g, b) = (i32::from(self.r), i32::from(self.g), i32::from(self.b));
        let (most, least) = (r.max(g).max(b), r.min(g).min(b));
        if most - least < 48 {
            return match most {
                0..=80 => 0,
                81..=180 => 8,
                _ => 7,
            };
        }
        let middle = (most + least) / 2;
        let bit = |v: i32, value: u8| if v > middle { value } else { 0 };
        bit(r, 1) + bit(g, 2) + bit(b, 4)
    }
}
