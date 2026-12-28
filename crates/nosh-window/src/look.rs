//! The colors of the window: the tokens of nosbar's own windows, dark and
//! light. The accent is the one in the settings.

use crate::canvas::mix;
use nosh_config::{Color, Mode, Palette, Rgb, Token};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tones {
    pub dark: bool,
    pub bg: Rgb,
    /// A card, and what goes loose over the window.
    pub pane: Rgb,
    /// What can be pressed, over a card.
    pub common: Rgb,
    pub hover: Rgb,
    /// A switch that is off.
    pub off: Rgb,
    pub line: Rgb,
    pub text: Rgb,
    pub text2: Rgb,
    pub text2_on: Rgb,
    pub text3: Rgb,
    pub accent: Rgb,
    pub on_accent: Rgb,
    pub error: Rgb,
    /// The background of a terminal, and its letters without a color.
    pub terminal: Rgb,
    pub letter: Rgb,
}

impl Tones {
    pub fn new(palette: &Palette, system: Mode) -> Self {
        // The sixteen colors of a terminal say nothing of a window.
        let mode = match palette.mode {
            Mode::Ansi => system,
            mode => mode,
        };
        let dark = mode != Mode::Light;
        let of = |dark_one: u32, light: u32| Rgb::from(if dark { dark_one } else { light });
        let token = |token, else_one| match palette.color(token) {
            Color::Rgb(rgb) => rgb,
            _ => else_one,
        };
        let accent = token(Token::Accent, of(0xf7_5e7d, 0xd1_1f42));
        let (ink, paper) = (Rgb::from(0x08_111f), Rgb::from(0xff_ffff));
        // As in nosbar for its own hues; any other color, what can be read.
        let own = if dark { ink } else { paper };
        let on_accent = if accent.contrast(own) >= 3.0 {
            own
        } else if dark {
            paper
        } else {
            ink
        };
        Self {
            dark,
            bg: of(0x00_0000, 0xff_ffff),
            pane: of(0x16_1718, 0xef_f1f4),
            common: of(0x24_2528, 0xe0_e3e9),
            hover: of(0x36_383d, 0xcb_d0da),
            off: of(0x4a_4d55, 0xae_b5c3),
            line: of(0x2a_2b2f, 0xd5_d9e0),
            text: of(0xdc_e2ec, 0x17_191d),
            text2: of(0x8f_99b5, 0x55_5d73),
            text2_on: of(0xb4_bcd0, 0x45_4c60),
            text3: of(0x5a_6178, 0x8c_94a8),
            accent,
            on_accent,
            error: token(Token::Error, of(0xf2_b036, 0x8b_6001)),
            terminal: of(0x16_181d, 0xfa_fafb),
            letter: token(Token::Text, of(0xdc_e2ec, 0x17_191d)),
        }
    }

    /// Between two of them, for one to become the other.
    #[must_use]
    pub fn mixed(&self, to: &Self, at: f32) -> Self {
        if at >= 1.0 {
            return *to;
        }
        macro_rules! each {
            ($($name:ident)*) => {
                Self { dark: to.dark, $($name: mix(self.$name, to.$name, at),)* }
            };
        }
        each!(bg pane common hover off line text text2 text2_on text3 accent on_accent error
            terminal letter)
    }

    /// How dark is what is under something loose: over white, much less.
    pub const fn shade(&self) -> f32 {
        if self.dark { 0.55 } else { 0.16 }
    }
}

/// The colors of a terminal that nosh does not choose: the first sixteen, and
/// the rest of the 256.
pub fn indexed(index: u8, tones: &Tones) -> Rgb {
    const DARK: [u32; 16] = [
        0x1c1f26, 0xf47a79, 0x6fd98f, 0xf2b036, 0x60a5fa, 0xc68af0, 0x3fd0bd, 0xdce2ec, 0x687084,
        0xff9dae, 0x95e6ad, 0xf7cf5a, 0x93c5fd, 0xd9b0f7, 0x7de3d5, 0xffffff,
    ];
    const LIGHT: [u32; 16] = [
        0x17191d, 0xb3363d, 0x1a8042, 0x8b6001, 0x2563cf, 0x813d9c, 0x0b7d74, 0x77767b, 0x555d73,
        0xd32046, 0x26a269, 0x946500, 0x3584e4, 0x9141ac, 0x12939e, 0x3d3846,
    ];
    match index {
        0..=15 => Rgb::from(if tones.dark { DARK } else { LIGHT }[usize::from(index)]),
        16..=231 => {
            let step = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            let i = index - 16;
            Rgb {
                r: step(i / 36),
                g: step(i / 6 % 6),
                b: step(i % 6),
            }
        }
        _ => {
            let v = 8 + (index - 232) * 10;
            Rgb { r: v, g: v, b: v }
        }
    }
}
