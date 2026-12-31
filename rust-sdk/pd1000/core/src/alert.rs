//! What is said when a receipt does not come out, and what can still be done about it: ported from
//! `include/print_alert.h` of Julien Dorra's printer-cam-lib. The program prints and reads the
//! keys; what a print did comes here as a [`Job`].
use crate::lcd::{self, CYAN, DARK, GREEN, Icon, WHITE};
use crate::receipt::{LINES, Line};
use core::fmt::Write;

/// The heating pulses of one printed line.
const PULSES: u32 = 64;
/// How long the alert waits for an answer, in ms.
pub const EXPIRES_MS: u32 = 60_000;
/// How long before a further attempt can be asked for, in ms.
pub const REST_MS: u32 = 5000;

/// Why the printer did not start, or stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Pins,
    NoPaper,
    TooHot,
    Thermistor,
    TooLong,
    Strobe,
}

/// What went wrong (`print_issue`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Issue {
    Driver(Stop),
    /// The printer was not ready when the program started.
    Unavailable,
    /// The printer or the screen is not at rest.
    Busy,
    /// The print went to its end, but the count of its lines or pulses is wrong.
    Count,
    /// The same for the feed.
    Feed,
    /// The end of the receipt is missing from the picture to print.
    Layout,
}

/// What a print was asked and what it did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Job {
    pub issue: Option<Issue>,
    pub asked: u32,
    pub lines: u32,
    pub asked_feed: u32,
    pub fed: u32,
    pub pulses: u32,
    /// The head's thermistor, 0 if no line was printed.
    pub adc: u16,
    /// Whether the printer had moved or heated when it stopped.
    started: bool,
}

/// What a further attempt would do (`retry_action`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Nothing: the alert can only be closed.
    Close,
    FinishRows,
    FinishFeed,
    TryAgain,
    /// The whole receipt again, on a new roll.
    Reprint,
}

impl Job {
    /// Refused before the printer was asked for anything (`print_rejected`).
    pub fn rejected(issue: Issue, feed: u32) -> Job {
        let asked = LINES as u32;
        let (lines, fed, pulses) = (0, 0, 0);
        let issue = Some(issue);
        Job { issue, asked, lines, asked_feed: feed, fed, pulses, adc: 0, started: false }
    }
    /// What the printer did (`print_result`): `asked` lines and a feed, why it stopped if it did,
    /// and its counts.
    pub fn done(
        (asked, asked_feed): (u32, u32),
        stop: Option<Stop>,
        (lines, fed, pulses): (u32, u32, u32),
        adc: u16,
    ) -> Job {
        let issue = if let Some(stop) = stop {
            Some(Issue::Driver(stop))
        } else if lines != asked || pulses != PULSES * asked {
            Some(Issue::Count)
        } else if fed != asked_feed {
            Some(Issue::Feed)
        } else {
            None
        };
        let started = pulses != 0 || fed != 0;
        let adc = if lines != 0 { adc } else { 0 };
        Job { issue, asked, lines, asked_feed, fed, pulses, adc, started }
    }
    /// The same counts, for a further attempt the printer was not at rest for.
    pub fn busy(self) -> Job {
        Job { issue: Some(Issue::Busy), ..self }
    }
    /// The counts of the whole receipt, after a second attempt that began at `lines` and `fed`.
    pub fn after(mut self, lines: u32, fed: u32, feed: u32) -> Job {
        self.lines += lines;
        self.fed += fed;
        (self.asked, self.asked_feed) = (LINES as u32, feed);
        self
    }

    /// Whether the print can go on, and how (`recovery_action`).
    pub fn action(&self) -> Action {
        let (n, whole) = (self.lines, LINES as u32);
        let Some(Issue::Driver(stop)) = self.issue else { return Action::Close };
        if self.asked != whole || n > whole || self.fed > self.asked_feed || stop == Stop::Strobe {
            return Action::Close;
        }
        if stop == Stop::NoPaper && self.started && n < whole {
            return Action::Reprint;
        }
        if self.pulses != PULSES * n || !matches!(stop, Stop::NoPaper | Stop::TooHot) {
            return Action::Close;
        }
        if !self.started {
            return Action::TryAgain;
        }
        if n == whole && self.fed < self.asked_feed {
            Action::FinishFeed
        } else if n != 0 && n < whole && self.fed == 0 {
            Action::FinishRows
        } else {
            Action::Close
        }
    }

    /// The number after E: the original's `pst_outcome`, or 20 and its `print_issue`.
    fn code(&self) -> u32 {
        match self.issue {
            None => 20,
            Some(Issue::Driver(stop)) => match (stop, self.started) {
                (Stop::Pins, _) => 1,
                (Stop::NoPaper, false) => 3,
                (Stop::TooHot, false) => 4,
                (Stop::Thermistor, false) => 5,
                (Stop::NoPaper, true) => 7,
                (Stop::TooLong, _) => 8,
                (Stop::TooHot, true) => 9,
                (Stop::Thermistor, true) => 10,
                (Stop::Strobe, _) => 12,
            },
            Some(Issue::Unavailable) => 22,
            Some(Issue::Busy) => 23,
            Some(Issue::Count) => 25,
            Some(Issue::Feed) => 26,
            Some(Issue::Layout) => 27,
        }
    }
}

/// The alert (`print_status`). `ready`: PRINT does what is written beside it.
pub fn draw(d: &mut [u16], job: &Job, action: Action, ready: bool, fr: bool) {
    let t = |french: &'static str, english: &'static str| if fr { french } else { english };
    let restart = t("RED@MARREZ LA CAM@RA", "RESTART THE CAMERA");
    let stop_printing = t("SUSPENDEZ LES TIRAGES", "STOP PRINTING");
    let (why, tip) = match job.issue {
        Some(Issue::Layout) => {
            (t("IMAGE TRONQU@E", "IMAGE INCOMPLETE"), t("REPRENEZ LA PHOTO", "RETAKE THE PHOTO"))
        }
        Some(Issue::Busy) => {
            (t("IMPRIMANTE OCCUP@E", "PRINTER BUSY"), t("PATIENTEZ UN INSTANT", "WAIT A MOMENT"))
        }
        Some(Issue::Count) => (t("TIRAGE INCOMPLET", "PRINT COUNT ERROR"), restart),
        Some(Issue::Feed) => (t("AVANCE INSUFFISANTE", "FEED COUNT ERROR"), restart),
        Some(Issue::Driver(Stop::NoPaper)) => (
            t("PAS DE PAPIER", "OUT OF PAPER"),
            if action == Action::Reprint {
                t("CHANGEZ LE ROULEAU", "REPLACE THE ROLL")
            } else {
                t("V@RIFIEZ LE ROULEAU", "CHECK THE ROLL")
            },
        ),
        Some(Issue::Driver(Stop::TooHot)) => {
            (t("TROP CHAUD", "PRINTER TOO HOT"), t("LAISSEZ REFROIDIR", "LET IT COOL DOWN"))
        }
        Some(Issue::Driver(Stop::Thermistor)) => {
            (t("ERREUR DE SONDE", "TEMPERATURE SENSOR"), stop_printing)
        }
        Some(Issue::Driver(Stop::Strobe)) => {
            (t("CHAUFFE INTERROMPUE", "HEATING STOPPED"), stop_printing)
        }
        _ => (t("IMPRIMANTE INDISPONIBLE", "PRINTER NOT READY"), restart),
    };
    let phase = if job.lines == LINES as u32 && job.fed < job.asked_feed {
        t("AVANCE INTERROMPUE", "FEED STOPPED")
    } else if job.pulses != 0 || job.lines != 0 {
        t("TIRAGE INTERROMPU", "PRINT STOPPED")
    } else {
        t("TIRAGE REFUS@", "PRINT REFUSED")
    };
    d.fill(DARK);
    lcd::centered(d, 9, phase, CYAN);
    lcd::centered(d, 37, why, GREEN);
    lcd::centered(d, 60, tip, WHITE);
    lcd::fill(d, 12, 84, 296, 2, CYAN);
    let of = t("SUR", "OF");
    let mut line = |y, ink, text: core::fmt::Arguments| {
        let mut s = Line::new();
        let _ = s.write_fmt(text);
        lcd::label(d, 12, y, &s, ink);
    };
    line(96, WHITE, format_args!("{} {} {of} {}", t("LIGNES", "ROWS"), job.lines, job.asked));
    line(119, WHITE, format_args!("{} {} {of} {}", t("AVANCE", "FEED"), job.fed, job.asked_feed));
    line(142, CYAN, format_args!("ADC {}    E{}", job.adc, job.code()));
    if action != Action::Close {
        if ready {
            let verb = match action {
                Action::FinishRows => t("FINIR LE TIRAGE", "FINISH PRINT"),
                Action::FinishFeed => t("FINIR L'AVANCE", "FINISH FEED"),
                Action::Reprint => t("R@IMPRIMER LA PHOTO", "REPRINT PHOTO"),
                _ => t("R@ESSAYER", "TRY AGAIN"),
            };
            lcd::action_label(d, Icon::Print, verb);
        } else {
            lcd::centered(d, 174, t("PATIENTEZ...", "PLEASE WAIT..."), CYAN);
        }
    }
    lcd::action_label(d, Icon::Back, t("FERMER L'ALERTE", "DISMISS ALERT"));
}

/// Whether the end of the dashed rule is on the receipt: the last ink before its edge, looked for
/// before it is printed (`print_game`).
pub fn whole(ticket: &[u8]) -> bool {
    ticket[99 * LINES + 727..=99 * LINES + 731].iter().all(|&v| v == 0)
}

/// Keeps the lines of the receipt from `from` on, packed at the start of the same buffer, and
/// returns them: a row for each dot still, but shorter.
pub fn remaining(ticket: &mut [u8], from: usize) -> &[u8] {
    let lines = LINES - from;
    let dots = ticket.len() / LINES;
    for dot in 0..dots {
        ticket.copy_within(dot * LINES + from..(dot + 1) * LINES, dot * lines);
    }
    &ticket[..dots * lines]
}
