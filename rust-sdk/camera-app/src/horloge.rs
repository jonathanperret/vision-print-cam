//! The Horloge page: the time, the alarm and its ringing, and the ticket printed when it is stopped.
//!
//! The application is taken to be the one in the flash: the power chip's alarm is set, for the next time only ([`apx::alarm`]), and
//! switches a camera that is off back on, into it. So the camera may turn off with an alarm set.
use crate::font::{BIG, Font, HUGE, SMALL, TEXT};
use crate::icons::Picture as Drawing;
use crate::lang::Lang;
use crate::settings::{Alarm, Settings, TICKET_PHOTO, TICKET_SUN};
use crate::theme::{self, Pair};
use crate::ui::{self, Canvas, Style};
use alloc::{format, string::String, vec::Vec};
use apx::{
    Frame, Key, alarm,
    clock::{self, DateTime},
    keyicon::Icon as KeyIcon,
    printer::Page,
    println,
    sound::{self, Note, Wave, note},
    time::Instant,
};

/// The words of this page and of its ticket.
pub struct Words {
    pub clock: &'static str,
    pub ticket: &'static str,
    pub sun: &'static str,
    pub last_photo: &'static str,
    pub nothing: &'static str,
    alarm: &'static str,
    no_alarm: &'static str,
    once: &'static str,
    every_day: &'static str,
    weekdays: &'static str,
    weekend: &'static str,
    no_day: &'static str,
    set_time: &'static str,
    hello: &'static str,
    /// From Monday.
    days: [&'static str; 7],
    months: [&'static str; 12],
}

const WORDS: [Words; 4] = [
    Words {
        clock: "Clock", ticket: "Alarm ticket", sun: "Sun", last_photo: "Last photo", nothing: "None",
        alarm: "Alarm", no_alarm: "no alarm", once: "once", every_day: "every day", weekdays: "Monday to Friday", weekend: "weekends",
        no_day: "no day chosen: only once", set_time: "set the time", hello: "Good morning!",
        days: ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"],
        months: ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
    },
    Words {
        clock: "Uhr", ticket: "Weckzettel", sun: "Sonne", last_photo: "Letztes Foto", nothing: "Keiner",
        alarm: "Wecker", no_alarm: "kein Wecker", once: "einmal", every_day: "jeden Tag", weekdays: "Montag bis Freitag", weekend: "am Wochenende",
        no_day: "kein Tag gewählt: nur einmal", set_time: "Uhr stellen", hello: "Guten Morgen!",
        days: ["Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag", "Sonntag"],
        months: ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"],
    },
    Words {
        clock: "Klok", ticket: "Wekbriefje", sun: "Zon", last_photo: "Laatste foto", nothing: "Geen",
        alarm: "Wekker", no_alarm: "geen wekker", once: "één keer", every_day: "elke dag", weekdays: "maandag tot vrijdag", weekend: "in het weekend",
        no_day: "geen dag gekozen: één keer", set_time: "zet de klok", hello: "Goedemorgen!",
        days: ["maandag", "dinsdag", "woensdag", "donderdag", "vrijdag", "zaterdag", "zondag"],
        months: ["januari", "februari", "maart", "april", "mei", "juni", "juli", "augustus", "september", "oktober", "november", "december"],
    },
    Words {
        clock: "Horloge", ticket: "Ticket du réveil", sun: "Soleil", last_photo: "Dernière photo", nothing: "Aucun",
        alarm: "Réveil", no_alarm: "pas de réveil", once: "une seule fois", every_day: "tous les jours", weekdays: "du lundi au vendredi", weekend: "le week-end",
        no_day: "aucun jour choisi : une seule fois", set_time: "réglez l'heure", hello: "Bonjour !",
        days: ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"],
        months: ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"],
    },
];

pub fn words(lang: Lang) -> &'static Words {
    &WORDS[lang as usize]
}

const ORANGE: u8 = 4;
const RED: u8 = 0;
const GREEN: u8 = 2;
/// Seconds: a snooze, and a ring nobody answers.
const SNOOZE: u32 = 9 * 60;
const UNANSWERED_MS: u32 = 120_000;
/// How often an unanswered alarm snoozes by itself before it gives up.
const BY_ITSELF: u8 = 3;
/// An alarm whose time passed while the application was busy still rings, this long after; so at a start that the chip says is the alarm's.
const LATE: u32 = 10 * 60;
/// At any other start, the clock has to be this close past the alarm's time.
const JUST: u32 = 3 * 60;
/// The fields of the editor: hour, minute, on or off, then the seven days.
const HOUR: usize = 0;
const MINUTE: usize = 1;
const ON: usize = 2;
const DAY: usize = 3;
const FIELDS: usize = DAY + 7;

const TUNE: &[Note] = &[
    note(784, 160), note(988, 160), note(1175, 160), note(1568, 320), note(0, 120), note(1175, 160), note(1568, 420), note(0, 700),
];

/// The day of the week of the count's day `day` (1 January 2000 was a Saturday): 0 Monday.
fn weekday(day: u32) -> usize {
    ((day + 5) % 7) as usize
}

/// The next time after `now` that the alarm is for, both in seconds since 2000.
fn next_time(a: Alarm, now: u32) -> Option<u32> {
    if !a.on {
        return None;
    }
    let today = now / 86_400;
    (today..=today + 7)
        .map(|day| (day, day * 86_400 + a.hour as u32 * 3600 + a.minute as u32 * 60))
        .find(|&(day, at)| at > now && (a.days == 0 || a.days >> weekday(day) & 1 != 0))
        .map(|(_, at)| at)
}

/// The last time up to `now` that the alarm was for.
fn last_time(a: Alarm, now: u32) -> Option<u32> {
    if !a.on {
        return None;
    }
    let today = now / 86_400;
    (today.saturating_sub(1)..=today)
        .rev()
        .map(|day| (day, day * 86_400 + a.hour as u32 * 3600 + a.minute as u32 * 60))
        .find(|&(day, at)| at <= now && (a.days == 0 || a.days >> weekday(day) & 1 != 0))
        .map(|(_, at)| at)
}

pub fn now() -> Option<u32> {
    clock::now().map(DateTime::seconds)
}

fn hm(at: u32) -> String {
    let t = DateTime::from_seconds(at);
    format!("{:02}:{:02}", t.hour, t.minute)
}

fn date_line(lang: Lang, t: DateTime) -> String {
    let w = words(lang);
    let day = w.days[weekday(t.seconds() / 86_400)];
    let month = w.months[t.month as usize - 1];
    match lang {
        Lang::Deutsch => format!("{day}, {}. {month}", t.day),
        _ => format!("{day} {} {month}", t.day),
    }
}

fn days_line(lang: Lang, days: u8) -> String {
    let w = words(lang);
    match days {
        0 => w.once.into(),
        0x7f => w.every_day.into(),
        0x1f => w.weekdays.into(),
        0x60 => w.weekend.into(),
        _ => (0..7).filter(|d| days >> d & 1 != 0).map(|d| w.days[d].chars().take(3).collect::<String>()).collect::<Vec<_>>().join(" "),
    }
}

pub enum Do {
    Stay,
    Leave,
    /// To the date and time of the settings.
    SetTime,
    /// The alarm as edited.
    Save(Alarm),
}

/// How a ring ends.
pub enum End {
    Stop,
    Snooze,
    GiveUp,
}

#[derive(Default)]
pub struct Horloge {
    edit: Option<(Alarm, usize)>,
    /// When it rings next, seconds since 2000, and whether that is a snooze.
    next: Option<u32>,
    snoozed: bool,
    /// Snoozes nobody asked for, since the alarm first rang.
    by_itself: u8,
    /// Since when it rings.
    ring: Option<Instant>,
    /// The clock as last read, and when.
    seen: Option<(u32, Instant)>,
}

impl Horloge {
    pub fn open(&mut self) {
        self.edit = None;
        match clock::now() {
            Some(t) => println!("camera: clock {:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.year, t.month, t.day, t.hour, t.minute, t.second),
            None => println!("camera: clock not set"),
        }
    }

    pub fn ringing(&self) -> bool {
        self.ring.is_some()
    }

    /// At the start of the application. The camera may have been switched on by the chip's alarm, with nobody there: it rings if the
    /// time of the alarm, or of a snooze, has just passed and nobody has stopped or set it since. `chip`: the alarm was pending when
    /// the camera came on, which is not known to be seen then. Else as [`Horloge::schedule`].
    pub fn start(&mut self, s: &Settings, chip: bool) {
        let a = s.alarm;
        let now = now();
        let due = now.and_then(|n| {
            let snooze = Some(s.alarm_snooze).filter(|&at| a.on && at <= n);
            let at = last_time(a, n).max(snooze).filter(|&at| at > s.alarm_done && n - at <= if chip { LATE } else { JUST })?;
            Some((n, at))
        });
        match due {
            Some((n, at)) => {
                println!("alarm: ringing at {}, from the start, {} s late, chip pending {chip}", hm(n), n - at);
                self.seen = Some((n, Instant::now()));
                self.ring = Some(Instant::now());
            }
            None => self.schedule(a),
        }
    }

    /// Plans the alarm from now on, whatever was planned or snoozed, and sets the chip's.
    pub fn schedule(&mut self, a: Alarm) {
        (self.snoozed, self.by_itself, self.ring) = (false, 0, None);
        let now = now();
        self.seen = now.map(|n| (n, Instant::now()));
        self.next = now.and_then(|n| next_time(a, n));
        match self.next {
            Some(at) => {
                let t = DateTime::from_seconds(at);
                let ok = alarm::arm(at);
                println!("alarm: next {:04}-{:02}-{:02} {:02}:{:02}, chip set: {ok}", t.year, t.month, t.day, t.hour, t.minute);
            }
            None => {
                // only what this application set: nothing is written otherwise
                if alarm::armed() {
                    alarm::disarm();
                    println!("alarm: off");
                }
            }
        }
    }

    /// Looks at the clock, twice a second. `Some(true)`: it starts to ring; `Some(false)`: the minute has changed.
    pub fn poll(&mut self, a: Alarm) -> Option<bool> {
        if self.ring.is_some() || self.seen.is_some_and(|(_, at)| at.ms_since() < 500) {
            return None;
        }
        let now = now()?;
        let before = self.seen.replace((now, Instant::now()));
        // the clock was set meanwhile: plan again
        if before.is_none_or(|(then, at)| now.abs_diff(then + at.ms_since() / 1000) > 5) {
            self.schedule(a);
            return Some(false);
        }
        if let Some(at) = self.next
            && now >= at
        {
            if now - at > LATE {
                self.schedule(a);
                return Some(false);
            }
            println!("alarm: ringing at {}, {} s late, chip pending {}", hm(now), now - at, alarm::pending());
            self.ring = Some(Instant::now());
            self.next = None;
            return Some(true);
        }
        (before.map(|(then, _)| then / 60) != Some(now / 60)).then_some(false)
    }

    /// The sound, a turn at a time: a tune that grows over a minute, whatever the volume of the settings.
    pub fn sound(&self, volume: u32) {
        let Some(since) = self.ring else { return };
        sound::set_volume((35 + since.ms_since() * 65 / 60_000).clamp(volume.min(100), 100));
        if !sound::busy(0) {
            sound::melody(0, TUNE, Wave::Triangle, 255);
        }
    }

    pub fn ring_key(&self, key: Key) -> Option<End> {
        match key {
            Key::Shutter => Some(End::Stop),
            Key::Power => None,
            _ => Some(End::Snooze),
        }
    }

    /// A ring nobody answers.
    pub fn unanswered(&mut self) -> Option<End> {
        if self.ring?.ms_since() < UNANSWERED_MS {
            return None;
        }
        if self.by_itself < BY_ITSELF {
            self.by_itself += 1;
            Some(End::Snooze)
        } else {
            Some(End::GiveUp)
        }
    }

    /// The time of the alarm, or of a snooze, that is due within two hours.
    pub fn soon(&self) -> Option<(u8, u8)> {
        let at = self.next.filter(|&at| now().is_some_and(|n| at.saturating_sub(n) <= 2 * 3600))?;
        let t = DateTime::from_seconds(at);
        Some((t.hour, t.minute))
    }

    /// When it is to ring next, a snooze or not.
    pub fn next(&self) -> Option<u32> {
        self.next
    }

    pub fn snooze(&mut self) {
        sound::release(0, 50);
        self.ring = None;
        self.next = now().map(|n| n + SNOOZE);
        self.snoozed = true;
        if let Some(at) = self.next {
            let ok = alarm::arm(at);
            println!("alarm: snoozed to {}, chip set: {ok}", hm(at));
        }
    }

    /// Silences it for good: the alarm as it is from now on, off if it was for once.
    pub fn stop(&mut self, mut a: Alarm) -> Alarm {
        sound::release(0, 50);
        self.ring = None;
        if a.days == 0 {
            a.on = false;
        }
        println!("alarm: stopped, {}", if a.on { "set for the next day" } else { "off" });
        self.schedule(a);
        a
    }

    pub fn key(&mut self, key: Key, s: &Settings) -> Do {
        let Some((mut a, field)) = self.edit else {
            return match key {
                Key::Shutter if clock::now().is_none() => Do::SetTime,
                Key::Shutter => {
                    self.edit = Some((s.alarm, HOUR));
                    println!("alarm: edit {:02}:{:02} on={} days={}", s.alarm.hour, s.alarm.minute, s.alarm.on as u8, s.alarm.days);
                    Do::Stay
                }
                Key::M => Do::SetTime,
                Key::Back => Do::Leave,
                _ => Do::Stay,
            };
        };
        let up = key == Key::Up;
        let turn = |v: u8, n: u8| if up { (v + 1) % n } else { (v + n - 1) % n };
        match key {
            Key::Up | Key::Down => {
                match field {
                    HOUR => a.hour = turn(a.hour, 24),
                    MINUTE => a.minute = turn(a.minute, 60),
                    ON => a.on = !a.on,
                    _ => a.days ^= 1 << (field - DAY),
                }
                // whoever turns the time means to be woken
                a.on |= field != ON;
                self.edit = Some((a, field));
            }
            Key::Shutter => self.edit = Some((a, (field + 1) % FIELDS)),
            Key::Back | Key::M => {
                self.edit = None;
                return Do::Save(a);
            }
            _ => {}
        }
        Do::Stay
    }

    pub fn draw(&self, frame: &mut Frame, s: &Settings) {
        let (w, t) = (words(s.lang), clock::now());
        theme::background(frame);
        let mark = |k: KeyIcon| String::from(k.marker());
        let back = |frame: &mut Frame| theme::text(frame, Pair::InkOnCream, &TEXT, &mark(KeyIcon::Back), 294, 6);
        if let Some((a, field)) = self.edit {
            theme::centred(frame, Pair::InkOnCream, &BIG, w.alarm, 160, 10);
            back(frame);
            for (i, (x, value)) in [(36, a.hour), (132, a.minute)].into_iter().enumerate() {
                let on = if i == field {
                    theme::round(frame, Pair::HueOnCream(ORANGE), x, 56, 86, 66, 14);
                    theme::centred(frame, Pair::InkOnCream, &TEXT, &mark(KeyIcon::Up), x + 43, 36);
                    theme::centred(frame, Pair::InkOnCream, &TEXT, &mark(KeyIcon::Down), x + 43, 124);
                    Pair::OnHue(ORANGE)
                } else {
                    theme::round(frame, Pair::WhiteOnCream, x, 56, 86, 66, 14);
                    Pair::InkOnWhite
                };
                // the figures, in the large font's top and foot
                let text = format!("{value:02}");
                theme::text(frame, on, &HUGE, &text, x + 43 - ui::width(&HUGE, &text) / 2, 50);
            }
            theme::text(frame, Pair::InkOnCream, &BIG, ":", 123, 76);
            if field == ON {
                theme::round(frame, Pair::InkOnCream, 228, 67, 80, 44, 22);
                theme::round(frame, Pair::WhiteOnCream, 231, 70, 74, 38, 19);
            }
            let (pill, on) = if a.on { (Pair::HueOnCream(GREEN), Pair::OnHue(GREEN)) } else { (Pair::GreyOnCream, Pair::WhiteOnGrey) };
            theme::round(frame, pill, 234, 73, 68, 32, 16);
            theme::centred(frame, on, &BIG, if a.on { s.lang.text().on } else { s.lang.text().off }, 268, 79);
            for d in 0..7 {
                let (x, y) = (12 + 43 * d as i32, 150);
                if field == DAY + d {
                    theme::round(frame, Pair::InkOnCream, x - 3, y - 3, 40, 40, 20);
                    theme::round(frame, Pair::WhiteOnCream, x - 1, y - 1, 36, 36, 18);
                }
                let (disc, on) = if a.days >> d & 1 != 0 {
                    (Pair::HueOnCream(ORANGE), Pair::OnHue(ORANGE))
                } else {
                    (Pair::GreyOnCream, Pair::WhiteOnGrey)
                };
                theme::round(frame, disc, x, y, 34, 34, 17);
                let initial: String = w.days[d].chars().take(1).flat_map(char::to_uppercase).collect();
                theme::centred(frame, on, &BIG, &initial, x + 17, y + 7);
            }
            theme::centred(frame, Pair::InkOnCream, &SMALL, w.no_day, 160, 196);
            theme::text(frame, Pair::InkOnCream, &TEXT, &mark(KeyIcon::Shutter), 140, 214);
            theme::icon(frame, Pair::InkOnCream, ui::Icon::Play, 166, 218);
            return;
        }
        back(frame);
        let Some(t) = t else {
            theme::centred(frame, Pair::InkOnCream, &HUGE, "--:--", 160, 14);
            let line = format!("{} {}", KeyIcon::Shutter.marker(), w.set_time);
            theme::centred(frame, Pair::InkOnCream, &TEXT, &line, 160, 150);
            return;
        };
        theme::centred(frame, Pair::InkOnCream, &HUGE, &format!("{:02}:{:02}", t.hour, t.minute), 160, 14);
        theme::centred(frame, Pair::InkOnCream, &TEXT, &date_line(s.lang, t), 160, 98);
        let a = s.alarm;
        let (bar, on) = if a.on { (Pair::HueOnCream(ORANGE), Pair::OnHue(ORANGE)) } else { (Pair::GreyOnCream, Pair::WhiteOnGrey) };
        theme::round(frame, bar, 24, 136, 272, 60, 18);
        theme::picture(frame, on, Drawing::Bell, 48, 30, 142);
        if a.on {
            let time = match self.next {
                Some(at) if self.snoozed => format!("zzz {}", hm(at)),
                _ => format!("{:02}:{:02}", a.hour, a.minute),
            };
            theme::text(frame, on, &BIG, &time, 84, 144);
            theme::text(frame, on, &SMALL, &days_line(s.lang, a.days), 84, 174);
        } else {
            // struck
            for i in 0..40 {
                theme::round(frame, Pair::WhiteOnGrey, 34 + i, 184 - i, 4, 4, 0);
            }
            theme::text(frame, on, &BIG, w.no_alarm, 84, 155);
        }
        theme::text(frame, on, &TEXT, &mark(KeyIcon::Shutter), 268, 156);
    }

    pub fn draw_ringing(&self, frame: &mut Frame, s: &Settings) {
        let t = clock::now();
        theme::round(frame, Pair::HueOnCream(ORANGE), 0, 0, 320, 240, 0);
        theme::picture(frame, Pair::OnHue(ORANGE), Drawing::Bell, 48, 136, 14);
        // sound, on both sides
        for (x, h) in [(122, 22), (110, 34), (195, 22), (207, 34)] {
            theme::round(frame, Pair::OnHue(ORANGE), x, 38 - h / 2, 4, h, 2);
        }
        if let Some(t) = t {
            theme::centred(frame, Pair::OnHue(ORANGE), &HUGE, &format!("{:02}:{:02}", t.hour, t.minute), 160, 68);
        }
        for x in [14, 166] {
            theme::round(frame, Pair::HueOnWhite(ORANGE), x, 164, 140, 62, 18);
        }
        theme::text(frame, Pair::InkOnWhite, &TEXT, &String::from(KeyIcon::Shutter.marker()), 40, 184);
        theme::round(frame, Pair::HueOnWhite(RED), 92, 180, 30, 30, 4);
        let keys = format!("{} {}", KeyIcon::Down.marker(), KeyIcon::M.marker());
        theme::text(frame, Pair::InkOnWhite, &TEXT, &keys, 182, 184);
        theme::centred(frame, Pair::InkOnWhite, &BIG, "zzz", 264, 172);
        theme::centred(frame, Pair::InkOnWhite, &SMALL, &format!("9 {}", s.lang.text().minute), 264, 202);
    }
}

/// Text on the paper, `up / down` times its size on the screen.
struct Ink<'a>(&'a mut Page, i32, i32);

impl Canvas for Ink<'_> {
    fn dot(&mut self, x: i32, y: i32, _: Style, cover: u8) {
        let Ink(page, up, down) = self;
        for py in y * *up / *down..(y + 1) * *up / *down {
            for px in x * *up / *down..(x + 1) * *up / *down {
                page.set(px, py, 255 - 85 * cover);
            }
        }
    }
}

/// A line in the middle of the paper, its top at `y`, twice the screen's size or as much as fits.
fn line(page: &mut Page, font: &Font, s: &str, y: i32) {
    let width = ui::width(font, s);
    let (up, down) = if 2 * width <= 380 { (2, 1) } else { (3, 2) };
    let x = (384 * down / up - width) / 2;
    ui::text(&mut Ink(page, up, down), font, s, x, y * down / up, Style::Text);
}

/// The sun drawing: a face and twelve rays around (192, `cy`).
fn sun(page: &mut Page, cy: i32) {
    // cosine and sine of the twelve angles, times 256
    const TURN: [(i32, i32); 12] =
        [(256, 0), (222, 128), (128, 222), (0, 256), (-128, 222), (-222, 128), (-256, 0), (-222, -128), (-128, -222), (0, -256), (128, -222), (222, -128)];
    let ring = |d2: i32, r: i32| d2 >= (r - 4) * (r - 4) && d2 <= (r + 4) * (r + 4);
    for y in -130..=130 {
        for x in -130..=130 {
            let d2 = x * x + y * y;
            let eye = [-25, 25].iter().any(|&e| (x - e) * (x - e) + (y + 20) * (y + 20) <= 81);
            let smile = y > 14 && ring(x * x + (y + 2) * (y + 2), 42);
            let ray = TURN.iter().any(|&(c, s)| {
                let (along, across) = ((x * c + y * s) / 256, (x * s - y * c) / 256);
                (92..=124).contains(&along) && across.abs() <= 5
            });
            if ring(d2, 72) || eye || smile || ray {
                page.set(192 + x, cy + y, 0);
            }
        }
    }
}

/// The ticket on the page: the greeting, the day and the time, then the drawing, the photo (320 x 240) or nothing.
pub fn ticket(page: &mut Page, s: &Settings, photo: Option<&[u8]>) {
    let kind = s.ticket;
    let photo = photo.filter(|_| kind == TICKET_PHOTO);
    page.reset(match photo {
        Some(_) => 480,
        None if kind == TICKET_SUN || kind == TICKET_PHOTO => 460,
        None => 196,
    });
    line(page, &BIG, words(s.lang).hello, 4);
    if let Some(t) = clock::now() {
        line(page, &TEXT, &date_line(s.lang, t), 60);
        let time = format!("{:02}:{:02}", t.hour, t.minute);
        ui::text(&mut Ink(page, 1, 1), &HUGE, &time, (384 - ui::width(&HUGE, &time)) / 2, 100, Style::Text);
    }
    match photo {
        // 360 x 270, an eighth larger than on the screen
        Some(luma) => {
            for y in 0..270 {
                for x in 0..360 {
                    page.set(12 + x, 196 + y, luma[(y * 8 / 9 * 320 + x * 8 / 9) as usize]);
                }
            }
        }
        // no photo to be had: the drawing
        None if kind == TICKET_SUN || kind == TICKET_PHOTO => sun(page, 324),
        None => {}
    }
}
