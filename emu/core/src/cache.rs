//! What the two caches hold, as an option (`--cache-contents`): code that was replaced in the RAM goes on running, and what a program stored is
//! not in the RAM yet when a DMA or an instruction fetch looks there. Without it the emulated CPU always sees the RAM, and only the time of hits and
//! misses is counted (cpu.rs), as it still is with it.
//!
//! Known (re/cpu.md): 8 KB each, 2 ways, 16-byte lines, a store loads its line first; turning the instruction cache off and on keeps the old code,
//! 0x2008 = 0 in between invalidates it. The stock firmware's routines skip addresses below 0x44000: the on-chip RAM is not cached. **Inferred**:
//! everything marked so below.
use crate::DDR_BASE;

const SETS: usize = 256;
const LINE: usize = 16;
const DIRTY: u32 = 1 << 31;
const NONE: u32 = u32::MAX >> 1;

#[derive(Clone)]
struct Side {
    tags: [[u32; 2]; SETS],
    /// The way not used last. **Inferred** that it is the one replaced.
    next: [u8; SETS],
    data: [[[u8; LINE]; 2]; SETS],
}
impl Side {
    const EMPTY: Side = Side { tags: [[NONE; 2]; SETS], next: [0; SETS], data: [[[0; LINE]; 2]; SETS] };
    #[inline(always)]
    fn find(&self, line: u32) -> Option<usize> {
        let tags = &self.tags[line as usize % SETS];
        if tags[0] & !DIRTY == line {
            Some(0)
        } else if tags[1] & !DIRTY == line {
            Some(1)
        } else {
            None
        }
    }
    fn write_back(&mut self, set: usize, way: usize, ddr: &mut [u8]) {
        let tag = self.tags[set][way];
        if tag & DIRTY != 0 {
            let at = (((tag & !DIRTY) << 4) - DDR_BASE) as usize;
            ddr[at..at + LINE].copy_from_slice(&self.data[set][way]);
            self.tags[set][way] = tag & !DIRTY;
        }
    }
    /// The way that holds the line, loaded from the RAM if it was not there.
    #[inline(always)]
    fn hold(&mut self, line: u32, ddr: &mut [u8]) -> usize {
        let set = line as usize % SETS;
        let way = match self.find(line) {
            Some(way) => way,
            None => {
                let way = self.next[set] as usize;
                self.write_back(set, way, ddr);
                let at = ((line << 4) - DDR_BASE) as usize;
                self.data[set][way].copy_from_slice(&ddr[at..at + LINE]);
                self.tags[set][way] = line;
                way
            }
        };
        self.next[set] = 1 - way as u8;
        way
    }
}

/// What an operation on a range of data lines does.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Range {
    /// 0x180c: the RAM has the changes afterwards (measured). **Inferred**: the lines
    /// stay, clean.
    WriteBack,
    /// 0x1814: written back, then invalidated. **Inferred**: the stock firmware draws its menu with the CPU and does only this before the screen's DMA
    /// reads it; without the writing back the emulated menu has stripes, which the camera's does not.
    Flush,
    /// 0x1804, in a stock routine that nothing calls (0x020274bc). **Inferred**, as what is left: invalidated, changes lost.
    Invalidate,
}

#[derive(Clone)]
pub struct Contents {
    code: Side,
    data: Side,
}
impl Contents {
    pub(crate) const EMPTY: Contents = Contents { code: Side::EMPTY, data: Side::EMPTY };

    /// The code line at `line` << 4, in the RAM: what a fetch sees, the data cache's stores left out.
    #[inline(always)]
    pub(crate) fn fetch(&mut self, line: u32, ddr: &mut [u8]) -> [u8; LINE] {
        let way = self.code.hold(line, ddr);
        self.code.data[line as usize % SETS][way]
    }
    /// `n` bytes inside one line of the RAM.
    #[inline(always)]
    pub(crate) fn load(&mut self, a: u32, n: usize, ddr: &mut [u8]) -> [u8; 4] {
        let way = self.data.hold(a >> 4, ddr);
        let mut b = [0; 4];
        let o = a as usize % LINE;
        b[..n].copy_from_slice(&self.data.data[(a >> 4) as usize % SETS][way][o..o + n]);
        b
    }
    #[inline(always)]
    pub(crate) fn store(&mut self, a: u32, bytes: &[u8], ddr: &mut [u8]) {
        let way = self.data.hold(a >> 4, ddr);
        let set = (a >> 4) as usize % SETS;
        let o = a as usize % LINE;
        self.data.data[set][way][o..o + bytes.len()].copy_from_slice(bytes);
        self.data.tags[set][way] |= DIRTY;
    }
    /// Is the code line just fetched not what the program stored there last?
    #[inline(always)]
    pub(crate) fn old_code(&self, line: u32, code: &[u8; LINE], ddr: &[u8]) -> bool {
        let at = ((line << 4) - DDR_BASE) as usize;
        match self.data.find(line) {
            Some(way) => self.data.data[line as usize % SETS][way] != *code,
            None => ddr[at..at + LINE] != *code,
        }
    }
    /// Is the data line of `a` one the program did not change, and the RAM changed under it (by a DMA)?
    #[inline(always)]
    pub(crate) fn old_data(&self, a: u32, ddr: &[u8]) -> bool {
        let (line, at) = (a >> 4, (a - DDR_BASE) as usize & !(LINE - 1));
        let set = line as usize % SETS;
        self.data.find(line).is_some_and(|way| self.data.tags[set][way] & DIRTY == 0 && self.data.data[set][way] != ddr[at..at + LINE])
    }
    pub(crate) fn invalidate_code(&mut self) {
        self.code = Side::EMPTY;
    }
    /// 0x1808 written: every data line forgotten, changed ones too, the cache on or off (measured).
    /// Returns how many changed lines were lost.
    pub(crate) fn empty_data(&mut self) -> usize {
        let lost = self.held().2;
        self.data = Side::EMPTY;
        lost
    }
    /// Lines from the one of `start` on. Not to be called with the cache off: the camera's does
    /// nothing then (measured for 0x180c).
    pub(crate) fn range(&mut self, what: Range, start: u32, lines: u32, ddr: &mut [u8]) {
        for line in (start >> 4)..(start >> 4).saturating_add(lines) {
            if let Some(way) = self.data.find(line) {
                let set = line as usize % SETS;
                if what != Range::Invalidate {
                    self.data.write_back(set, way, ddr);
                }
                if what != Range::WriteBack {
                    self.data.tags[set][way] = NONE;
                }
            }
        }
    }
    /// Puts what the CPU sees and the RAM does not have in `bytes`, the RAM from `a` on.
    pub(crate) fn overlay(&self, a: u32, bytes: &mut [u8]) {
        for (set, tags) in self.data.tags.iter().enumerate() {
            for (way, &tag) in tags.iter().enumerate().filter(|(_, t)| **t & DIRTY != 0) {
                let line = (tag & !DIRTY) << 4;
                for (i, &b) in self.data.data[set][way].iter().enumerate() {
                    if let Some(to) = (line + i as u32).checked_sub(a).and_then(|o| bytes.get_mut(o as usize)) {
                        *to = b;
                    }
                }
            }
        }
    }
    /// The first line of these `n` bytes that the program changed and the RAM does not have yet.
    pub(crate) fn unwritten(&self, a: u32, n: u32) -> Option<u32> {
        let (first, last) = (a >> 4, a.saturating_add(n.max(1) - 1) >> 4);
        let tags = self.data.tags.iter().flatten().filter(|&&t| t & DIRTY != 0).map(|&t| t & !DIRTY);
        tags.filter(|t| (first..=last).contains(t)).min().map(|line| line << 4)
    }
    /// (code lines, data lines, of these not in the RAM yet) held.
    pub(crate) fn held(&self) -> (usize, usize, usize) {
        let count = |side: &Side, dirty: u32| side.tags.iter().flatten().filter(|&&t| t & !DIRTY != NONE && t & dirty == dirty).count();
        (count(&self.code, 0), count(&self.data, 0), count(&self.data, DIRTY))
    }
}

#[test]
fn as_on_the_camera() {
    let mut ddr = alloc::vec![0u8; crate::DDR_SIZE as usize];
    let mut c = alloc::boxed::Box::new(Contents::EMPTY);
    let line = DDR_BASE >> 4;
    ddr[0] = 1;
    assert_eq!(c.fetch(line, &mut ddr)[0], 1);
    // new code, written through the data cache and then back: still the old one, until the code is invalidated
    c.store(DDR_BASE, &[2], &mut ddr);
    assert_eq!((ddr[0], c.load(DDR_BASE, 1, &mut ddr)[0]), (1, 2));
    c.range(Range::WriteBack, DDR_BASE, 1, &mut ddr);
    assert_eq!((ddr[0], c.fetch(line, &mut ddr)[0]), (2, 1));
    c.invalidate_code();
    assert_eq!(c.fetch(line, &mut ddr)[0], 2);
    // a DMA's bytes are not seen before the line is invalidated
    ddr[0] = 3;
    assert_eq!(c.load(DDR_BASE, 1, &mut ddr)[0], 2);
    c.range(Range::Flush, DDR_BASE, 1, &mut ddr);
    assert_eq!(c.load(DDR_BASE, 1, &mut ddr)[0], 3);
    // 0x1808 loses what was stored and not written back
    c.store(DDR_BASE, &[9], &mut ddr);
    assert_eq!(c.empty_data(), 1);
    assert_eq!((ddr[0], c.load(DDR_BASE, 1, &mut ddr)[0]), (3, 3));
    // two more lines of the same set push a changed one out, to the RAM
    c.store(DDR_BASE, &[4], &mut ddr);
    c.load(DDR_BASE + 0x1000, 4, &mut ddr);
    assert_eq!(ddr[0], 3);
    c.load(DDR_BASE + 0x2000, 4, &mut ddr);
    assert_eq!(ddr[0], 4);
}
