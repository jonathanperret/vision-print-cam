//! The pins: banks A to E of 16. A bank's registers are 4 apart; the kinds of register are 0x40 apart.
use crate::spr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bank {
    A,
    B,
    C,
    D,
    E,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pull {
    None,
    Up,
    Down,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pin {
    level: u32,
    mask: u32,
}
// from the bank's level register
const INPUT: u32 = 0x40;
const PULL_UP: u32 = 0x80;
const PULL_DOWN: u32 = 0xc0;
const FORCE_HIGH: u32 = 0x1c0;
const FORCE_LOW: u32 = 0x200;
/// The pin is the program's, not a peripheral's.
const GPIO: u32 = 0x380;

impl Pin {
    pub const fn new(bank: Bank, number: u32) -> Pin {
        assert!(number < 16);
        Pin { level: 0x8000 + 4 * bank as u32, mask: 1 << number }
    }
    /// Stock 0x0203300c. What 0x100 and 0x140 do is not known; it clears both.
    fn configure(self, input: bool, pull: Pull) {
        let assign = |kind: u32, on: bool| spr::update(self.level + kind, self.mask, if on { self.mask } else { 0 });
        assign(GPIO, true);
        assign(0x100, false);
        assign(0x140, false);
        assign(INPUT, input);
        assign(FORCE_HIGH, false);
        assign(FORCE_LOW, false);
        assign(PULL_UP, pull == Pull::Up);
        assign(PULL_DOWN, pull == Pull::Down);
    }
    /// The level goes before the direction: the pin never shows another.
    pub fn output(self, high: bool) {
        self.set(high);
        self.configure(false, Pull::None);
    }
    pub fn input(self, pull: Pull) {
        self.configure(true, pull);
    }
    /// Stock 0x02033238.
    pub fn set(self, high: bool) {
        spr::update(self.level, self.mask, if high { self.mask } else { 0 });
    }
    /// Stock 0x02033260.
    pub fn is_high(self) -> bool {
        spr::read(self.level) & self.mask != 0
    }
}
