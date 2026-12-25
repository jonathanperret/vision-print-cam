//! The settings, kept on the card in [`PATH`] as `name=value` lines. Without a card they last until the camera is turned off.
use crate::lang::Lang;
use alloc::{format, string::String};

pub const PATH: &str = "/CAMERA.CFG";
pub const VOLUME_MAX: u8 = 7;
pub const SAVER_MINUTES: [u8; 4] = [0, 1, 2, 3];
pub const OFF_MINUTES: [u8; 4] = [0, 1, 3, 5];
pub const LOOP_MINUTES: [u8; 4] = [0, 1, 5, 10];

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub print: bool,
    pub lang: Lang,
    /// Prints in black and white dots, not greys.
    pub dots: bool,
    /// The stock firmware's print density: 1 low, 2 normal, 3 high.
    pub density: u8,
    /// The date and time written on photos.
    pub stamp: bool,
    /// Photos made of three exposures ([`apx::hdr`]).
    pub hdr: bool,
    /// Minutes; 0 is never.
    pub saver: u8,
    pub off: u8,
    pub volume: u8,
    /// Loop recording: the minutes of a piece, 0 for one film.
    pub looped: u8,
}

impl Settings {
    pub const DEFAULT: Settings = Settings { print: false, lang: Lang::Francais, dots: false, density: 2, stamp: false, hdr: false, saver: 2, off: 5, volume: 5, looped: 0 };

    pub fn to_text(self) -> String {
        format!(
            "print={}\nlanguage={}\ndots={}\ndensity={}\nstamp={}\nhdr={}\nsaver={}\noff={}\nvolume={}\nloop={}\n",
            self.print as u8, self.lang.code(), self.dots as u8, self.density, self.stamp as u8, self.hdr as u8, self.saver, self.off, self.volume, self.looped
        )
    }
    /// What it does not know or cannot read keeps the default.
    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::DEFAULT;
        for (name, value) in text.lines().filter_map(|l| l.trim().split_once('=')) {
            let number = value.parse::<u8>().ok();
            match name {
                "print" => s.print = value == "1",
                "language" => s.lang = Lang::ALL.into_iter().find(|l| l.code() == value).unwrap_or(s.lang),
                "dots" => s.dots = value == "1",
                "density" => s.density = number.filter(|n| (1..=3).contains(n)).unwrap_or(s.density),
                "stamp" => s.stamp = value == "1",
                "hdr" => s.hdr = value == "1",
                "saver" => s.saver = number.filter(|n| SAVER_MINUTES.contains(n)).unwrap_or(s.saver),
                "off" => s.off = number.filter(|n| OFF_MINUTES.contains(n)).unwrap_or(s.off),
                "volume" => s.volume = number.filter(|&n| n <= VOLUME_MAX).unwrap_or(s.volume),
                "loop" => s.looped = number.filter(|n| LOOP_MINUTES.contains(n)).unwrap_or(s.looped),
                _ => {}
            }
        }
        s
    }
}
