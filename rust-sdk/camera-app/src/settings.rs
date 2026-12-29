//! The settings, kept on the card in [`PATH`] as `name=value` lines. Without a card they last until the camera is turned off.
use crate::lang::Lang;
use alloc::{format, string::String};

pub use apx::volume::{MAX as VOLUME_MAX, PATH};
pub const SAVER_MINUTES: [u8; 4] = [0, 1, 2, 3];
pub const OFF_MINUTES: [u8; 4] = [0, 1, 3, 5];
pub const LOOP_MINUTES: [u8; 4] = [0, 1, 5, 10];

/// What the alarm's ticket carries.
pub const TICKET_SUN: u8 = 0;
pub const TICKET_PHOTO: u8 = 1;
pub const TICKET_NONE: u8 = 2;

/// The alarm of the Horloge page.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Alarm {
    pub on: bool,
    pub hour: u8,
    pub minute: u8,
    /// Bit 0 Monday to bit 6 Sunday; none: once.
    pub days: u8,
}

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
    /// The New Year theme ([`crate::newyear`]).
    pub new_year: bool,
    /// Minutes; 0 is never.
    pub saver: u8,
    pub off: u8,
    pub volume: u8,
    /// Loop recording: the minutes of a piece, 0 for one film.
    pub looped: u8,
    pub alarm: Alarm,
    pub ticket: u8,
    /// When the alarm was last set or stopped, seconds since 2000: no start rings for a time before it.
    pub alarm_done: u32,
    /// The time a snooze goes to, seconds since 2000: the alarm that may switch the camera on is then not the one set.
    pub alarm_snooze: u32,
}

impl Settings {
    pub const DEFAULT: Settings = Settings { print: false, lang: Lang::Francais, dots: false, density: 3, stamp: false, hdr: false, new_year: false, saver: 2, off: 5, volume: 5, looped: 0,
        alarm: Alarm { on: false, hour: 7, minute: 0, days: 0 }, ticket: TICKET_SUN, alarm_done: 0, alarm_snooze: 0 };

    pub fn to_text(self) -> String {
        let Alarm { on, hour, minute, days } = self.alarm;
        format!(
            "print={}\nlanguage={}\ndots={}\ndensity={}\nstamp={}\nhdr={}\ntheme={}\nsaver={}\noff={}\nvolume={}\nloop={}\nalarm={hour:02}:{minute:02}\nalarm-on={}\nalarm-days={days}\nticket={}\nalarm-done={}\nalarm-snooze={}\n",
            self.print as u8, self.lang.code(), self.dots as u8, self.density, self.stamp as u8, self.hdr as u8, self.new_year as u8, self.saver, self.off, self.volume, self.looped, on as u8, self.ticket, self.alarm_done, self.alarm_snooze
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
                "theme" => s.new_year = value == "1",
                "saver" => s.saver = number.filter(|n| SAVER_MINUTES.contains(n)).unwrap_or(s.saver),
                "off" => s.off = number.filter(|n| OFF_MINUTES.contains(n)).unwrap_or(s.off),
                "volume" => s.volume = number.filter(|&n| n <= VOLUME_MAX).unwrap_or(s.volume),
                "loop" => s.looped = number.filter(|n| LOOP_MINUTES.contains(n)).unwrap_or(s.looped),
                "alarm" => {
                    if let Some((Ok(hour @ 0..24), Ok(minute @ 0..60))) = value.split_once(':').map(|(h, m)| (h.parse(), m.parse())) {
                        (s.alarm.hour, s.alarm.minute) = (hour, minute);
                    }
                }
                "alarm-on" => s.alarm.on = value == "1",
                "alarm-days" => s.alarm.days = number.filter(|&n| n < 128).unwrap_or(s.alarm.days),
                "alarm-done" => s.alarm_done = value.parse().unwrap_or(s.alarm_done),
                "alarm-snooze" => s.alarm_snooze = value.parse().unwrap_or(s.alarm_snooze),
                "ticket" => s.ticket = number.filter(|&n| n <= TICKET_NONE).unwrap_or(s.ticket),
                _ => {}
            }
        }
        s
    }
}
