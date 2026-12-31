//! What to do of a print that did not go well (printer-cam-lib's include/print_alert.h): only what
//! is known to be left is printed again, and only when the user asks.

/// How a job ended, by the original driver's numbers, which the screen shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Outcome {
    #[default]
    NotRun = 0,
    RefusedPins = 1,
    /// Too dark.
    RefusedPage = 2,
    RefusedNoPaper = 3,
    RefusedHot = 4,
    RefusedThermistor = 5,
    Done = 6,
    PaperOut = 7,
    StoppedHot = 9,
    StoppedThermistor = 10,
    StoppedStrobe = 12,
}

/// A job: what was asked and what was done.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Job {
    pub outcome: Outcome,
    pub asked: u32,
    pub printed: u32,
    pub asked_feed: u32,
    pub fed: u32,
    /// Pulses, and dots heated, each counted once a pulse.
    pub pulses: u32,
    pub heated: u32,
    /// The last reading of the head's thermistor after a line; 0 without one.
    pub thermistor: u16,
}

/// What is wrong; the numbers are the original's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Issue {
    /// What [`Job::outcome`] says.
    Driver = 1,
    Unavailable = 2,
    Busy = 3,
    Dark = 4,
    /// The job says that it is done, and its figures do not.
    Count = 5,
    Feed = 6,
    Layout = 7,
}

/// What can be offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    CloseOnly,
    /// The lines that are left.
    FinishRows,
    /// The feed that is left.
    FinishFeed,
    TryFirst,
    /// All of it again, on another roll.
    NewRoll,
}

const PULSES: u32 = 64;

impl Job {
    /// Of a print that was not started.
    pub fn refused(asked: u32, asked_feed: u32) -> Job {
        Job {
            asked,
            asked_feed,
            ..Job::default()
        }
    }
    /// What is wrong with a job that ran, if something is. `heated`: what its lines were to heat.
    pub fn issue(&self, lines: u32, feed: u32, heated: u32) -> Option<Issue> {
        if self.outcome != Outcome::Done {
            return Some(Issue::Driver);
        }
        let expected = if lines > 0 { heated } else { 0 };
        if (self.asked, self.printed) != (lines, lines)
            || self.pulses != PULSES * lines
            || self.heated != expected
        {
            return Some(Issue::Count);
        }
        ((self.asked_feed, self.fed) != (feed, feed)).then_some(Issue::Feed)
    }

    /// What can be done of this print of `rows` lines, `heated` in all, after `issue`.
    pub fn recovery(&self, issue: Issue, rows: u32, feed: u32, heated: u32) -> Action {
        let n = self.printed;
        if issue != Issue::Driver
            || (self.asked, self.asked_feed) != (rows, feed)
            || n > rows
            || self.fed > feed
        {
            return Action::CloseOnly;
        }
        if self.outcome == Outcome::PaperOut && n < rows {
            return Action::NewRoll;
        }
        // stopped inside a line
        if self.pulses != PULSES * n {
            return Action::CloseOnly;
        }
        if matches!(self.outcome, Outcome::RefusedNoPaper | Outcome::RefusedHot)
            && (n, self.fed) == (0, 0)
        {
            return Action::TryFirst;
        }
        if !matches!(self.outcome, Outcome::StoppedHot | Outcome::PaperOut) {
            return Action::CloseOnly;
        }
        if n == rows && self.fed < feed && self.heated == heated {
            return Action::FinishFeed;
        }
        if n > 0 && n < rows && self.fed == 0 {
            Action::FinishRows
        } else {
            Action::CloseOnly
        }
    }
}
