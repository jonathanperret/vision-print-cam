//! The strip: three prints of a square, 5 s apart, and what may be done when one of them stopped
//! (`print_alert.h`, `receipt.h` and `job.h` of printer-cam-lib, `firmware/guarded_print.h` of the
//! program).
use crate::compose::{SIZE, Square};

/// Lines of one mix.
pub const LINES: u32 = SIZE as u32;
/// Pulses of the head for a line: two halves, 32 levels of grey.
const PULSES: u32 = 64;

/// Blank lines after a part, 0 to 2: a gap, or what brings the end of the strip out of the camera.
pub fn feed_after(part: u32) -> u32 {
    if part == 2 { 80 } else { 8 }
}

/// How a print ended, with the original's numbers, which the alert shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Outcome {
    #[default]
    NotRun = 0,
    RefusedPins = 1,
    RefusedNoPaper = 3,
    RefusedHot = 4,
    RefusedThermistor = 5,
    Done = 6,
    PaperOut = 7,
    TooLong = 8,
    StoppedHot = 9,
    StoppedThermistor = 10,
    StoppedStrobe = 12,
}
/// What is wrong besides, or instead; the alert shows 20 and these numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Issue {
    #[default]
    None = 0,
    /// [`Outcome`] says.
    Driver = 1,
    Unavailable = 2,
    Busy = 3,
    Dark = 4,
    Count = 5,
    Feed = 6,
}

/// One part of the strip, as far as it is printed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Job {
    /// 1 to 3.
    pub number: u32,
    pub issue: Issue,
    pub outcome: Outcome,
    pub lines: u32,
    pub lines_asked: u32,
    pub fed: u32,
    pub feed_asked: u32,
    pub pulses: u32,
    /// The thermistor of the head, as the ADC gives it; lower is hotter.
    pub adc: u32,
}
/// What is offered after a print that stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Retry {
    CloseOnly,
    FinishRows,
    FinishFeed,
    TryFirst,
    NewRoll,
}
impl Job {
    /// One that did not start.
    pub fn rejected(number: u32, issue: Issue, feed: u32) -> Job {
        Job {
            number,
            issue,
            lines_asked: LINES,
            feed_asked: feed,
            ..Job::default()
        }
    }
    /// One that ended: whether its counts are those of a whole print is looked at here.
    pub fn checked(mut self) -> Job {
        self.issue = Issue::Driver;
        if self.outcome == Outcome::Done {
            if self.lines != self.lines_asked || self.pulses != PULSES * self.lines {
                self.issue = Issue::Count;
            } else if self.fed != self.feed_asked {
                self.issue = Issue::Feed;
            }
        }
        self
    }
    pub fn failed(&self) -> bool {
        self.issue != Issue::None && (self.issue != Issue::Driver || self.outcome != Outcome::Done)
    }
    pub fn retry(&self) -> Retry {
        let n = self.lines;
        if self.issue != Issue::Driver
            || self.lines_asked != LINES
            || n > LINES
            || self.fed > self.feed_asked
        {
            return Retry::CloseOnly;
        }
        if self.outcome == Outcome::PaperOut && n < LINES {
            return Retry::NewRoll;
        }
        if self.pulses != PULSES * n {
            return Retry::CloseOnly;
        }
        match self.outcome {
            Outcome::RefusedNoPaper | Outcome::RefusedHot if n == 0 && self.fed == 0 => {
                Retry::TryFirst
            }
            Outcome::StoppedHot | Outcome::PaperOut if n == LINES && self.fed < self.feed_asked => {
                Retry::FinishFeed
            }
            Outcome::StoppedHot | Outcome::PaperOut if (1..LINES).contains(&n) && self.fed == 0 => {
                Retry::FinishRows
            }
            _ => Retry::CloseOnly,
        }
    }
}

/// How much of a page is heated, in percent, and whether that is little enough to print it: 75 at
/// most.
pub fn heat(page: &[u8]) -> (u32, bool) {
    let heated: u32 = page.iter().map(|&v| 32 - (v as u32).div_ceil(8)).sum();
    let all = page.len() as u64 * 32;
    (
        (heated as u64 * 100 / all.max(1)) as u32,
        all > 0 && heated as u64 * 100 <= 75 * all,
    )
}

/// The columns of a square from `skip` on, as a page of their own: what is left to print.
pub fn rest<'a>(square: &Square, skip: usize, out: &'a mut Square) -> &'a [u8] {
    let lines = SIZE - skip;
    for (row, out) in square.chunks_exact(SIZE).zip(out.chunks_exact_mut(lines)) {
        out.copy_from_slice(&row[skip..]);
    }
    &out[..SIZE * lines]
}
