//! Interrupts for RAM images (`VPCEMU_IRQ=...`, made for the C program irqtests, in Git up to commit 66027d4): the controller at 0x4800..0x480c, timers 1..3 with their
//! acknowledge registers, entry through vectors 0x50 and 0x80, and l.rfe. The timers count for every program in RAM; the delivery starts when a program lets interrupts in.
//!
//! From the stock firmware's code (see re/interrupts.md): the registers, the line numbers, which bit of SPR 0x18 enables which vector.
//! From the camera (irqtests, 2026-12-23): 0x4804 bit n = 0 sends line n to vector 0x50, 0x480c reads 0 when nothing is pending, SPR 0x18
//! holds the compare flag (bit 9) and the carry (bit 10), for reading and writing. Inferred: with bit 14 of 0x18 clear, vectors are the
//! BootROM's, not the slots in on-chip RAM; the model then stops.
//! Also from the camera (irqtests, second run, 14:40): SPR 0x40 holds the return address (0x20 reads 0); entry clears only the enable bit of its own
//! vector; l.rfe gives back the flags and that bit; vector 0x80 goes first when both are due and interrupts a handler of 0x50, not the
//! reverse; a handler that sets its own enable bit again is not interrupted by its own vector; an l.rfe from 0x80 gives back r2..r13 and the
//! odd registers from r15 on (`KEPT_BY_80`), one from 0x50 none.
//! 0x480c bits 24 to 26 show what is being served. Entry costs what I8 measured (third run, 14:50): nothing more when the program stays in one
//! small loop, else 5 or more counts of timer 3 (8 cycles each), and now and then many more while a frame goes to the screen. The figures are
//! the camera's; `entry_cycles` only draws from them: which interrupt is late, and what counts as a small loop, are **invented**.
//! Options, separated by commas, the others to check that irqtests reports a different behaviour for what it is:
//!   on         as measured
//!   nobank     l.rfe from 0x80 gives no register back
//!   otherset   the handler at 0x80 starts with registers of its own (0)
//!   noflags    l.rfe does not give compare flag and carry back
//!   nopreempt  entry clears both enable bits, 0x50 goes first
//!   never      no interrupt is ever delivered
//!   stall:XXXX reading SPR XXXX (hex) stops the CPU
use crate::{elog, Emu, Host, RUNNING, STOP_FAULT};
use alloc::{string::String, vec::Vec};

/// Registers that l.rfe gives back after vector 0x80: r2..r13, r15, r17 .. r31.
pub(crate) const KEPT_BY_80: u32 = 0xaaaa_bffc;

/// Timers 1 to 3 as a program in RAM sees them: they count whether or not the program takes interrupts.
#[derive(Default, Clone, Copy)]
pub(crate) struct Timer {
    last_ps: u64,
    rest_ps: u64,
    count: u32,
    pending: bool,
}
struct Entry {
    vector: u32,
    regs: [u32; 32],
    sr18: u32,
    flags: (bool, bool),
}
#[derive(Default)]
pub struct Irq {
    nobank: bool,
    otherset: bool,
    noflags: bool,
    nopreempt: bool,
    never: bool,
    stall: Vec<u32>,
    entries: Vec<Entry>,
    /// 1 KB blocks the program was seen in since the last interrupt, one bit each (address bits 10..15)
    places: u64,
    draws: u32,
}

/// 0x480c bits 24..26 while handlers run, the innermost last (camera: 1 in 0x50, 2 in 0x80, 6 in 0x80 inside 0x50).
pub(crate) fn serving(vectors: impl Iterator<Item = u32>) -> u32 {
    let (mut low, mut high) = (false, false);
    for v in vectors {
        if v == 0x50 { low = true } else { high = true }
    }
    match (low, high) {
        (false, false) => 0,
        (true, false) => 1 << 24,
        (false, true) => 2 << 24,
        (true, true) => 6 << 24,
    }
}

/// Extra cycles from the interrupt to the first instruction of its handler, over the shortest delay seen on the camera (I8).
fn entry_cycles(places: u64, screen: bool, draw: u32) -> u64 {
    if places.count_ones() <= 4 {
        return 0;
    }
    // of 4000 interrupts with the screen's DMA running: how many had a delay of 8 n .. 8 n + 7 counts, n = 0, 1, ...
    const SCREEN: [u32; 12] = [2275, 1581, 46, 38, 25, 19, 2, 5, 5, 3, 0, 1];
    const QUIET: [u32; 2] = [2616, 1384];
    let mut left = draw % 4000;
    for (n, &many) in if screen { &SCREEN[..] } else { &QUIET[..] }.iter().enumerate() {
        if left < many {
            // the shortest was 5 counts, the shortest in an idle loop 1; within a group, near its lower end
            return 8 * if n == 0 { 4 } else { 8 * n as u64 + (draw as u64 >> 16) % 2 };
        }
        left -= many;
    }
    8 * 90
}

impl Irq {
    pub fn parse(text: &str) -> Result<Irq, String> {
        let mut q = Irq::default();
        for word in text.split(',') {
            match word.trim() {
                "on" | "1" => {}
                "nobank" => q.nobank = true,
                "otherset" => q.otherset = true,
                "noflags" => q.noflags = true,
                "nopreempt" => q.nopreempt = true,
                "never" => q.never = true,
                w => match w.strip_prefix("stall:").and_then(|h| u32::from_str_radix(h, 16).ok()) {
                    Some(s) => q.stall.push(s),
                    None => return Err(alloc::format!("IRQ: unknown word {}", w)),
                },
            }
        }
        Ok(q)
    }
}

/// Lines pending whatever a program does: 12, whose peripheral is not known (measured in our programs, the ADC on, off and without its clock, 2026-12-25).
/// The camera had 5 (PMIC) and 6 (loudspeaker) pending as well at that moment; not here.
pub(crate) const ALWAYS: u32 = 1 << 12;

/// 0x480c for the lines pending and let through: the lowest of vector 0x50 in bits 0..4, of 0x80 in 16..20.
pub(crate) fn number(pending: u32, route: u32) -> u32 {
    let first = |m: u32| if m == 0 { 0 } else { m.trailing_zeros() };
    first(pending & !route) | first(pending & route) << 16
}

/// Line n's timer registers (control, count, reload), or None for timer 0, which soc.rs models.
fn timer_of(s: u32) -> Option<usize> {
    (0x9810..=0x983c).contains(&s).then(|| ((s - 0x9800) >> 4) as usize)
}

impl<H: Host> Emu<H> {
    /// 0x480c without the interrupt model (nothing is delivered then).
    pub(crate) fn idle_irq_number(&mut self) -> u32 {
        number(self.irq_pending(), self.sprv[0x4804])
    }
    /// A read of a timer's count, for a program in RAM.
    pub(crate) fn timer_read(&mut self, s: u32) -> Option<u32> {
        let n = timer_of(s).filter(|_| s & 0xf == 4 && self.stock.is_none())?;
        self.irq_timer_update(n);
        Some(self.timers[n].count)
    }
    /// A write to a timer's registers or to its status, for a program in RAM; true = done here.
    pub(crate) fn timer_write(&mut self, s: u32, v: u32) -> bool {
        if self.stock.is_some() {
            return false;
        }
        if let Some(n) = timer_of(s) {
            self.irq_timer_update(n);
            self.sprv[s as usize] = v;
            if s & 0xf == 4 {
                (self.timers[n].count, self.timers[n].rest_ps) = (v & 0xffff, 0);
            }
            return true;
        }
        if (0x98ac..=0x98b4).contains(&s) {
            if v & 0x20 != 0 {
                self.timers[((s - 0x98a8) >> 2) as usize].pending = false;
            }
            self.sprv[s as usize] = v & !0x20;
            return true;
        }
        false
    }
    fn irq_timer_update(&mut self, n: usize) {
        let now = self.now_ps();
        let (ctl, period) = (self.sprv[0x9800 + 0x10 * n], self.sprv[0x9808 + 0x10 * n] as u64);
        let step = (self.period_ps as u64) << ((ctl >> 11) & 7);
        // without its clock (clock gates 10 to 13 of 0x8840) a timer stands still
        let clock = ctl & 1 == 0 || self.clocked(crate::wiring::Peripheral::Timer(n as u32));
        let t = &mut self.timers[n];
        let total = t.rest_ps + now.saturating_sub(t.last_ps);
        t.last_ps = now;
        if ctl & 1 == 0 || !clock {
            t.rest_ps = 0;
            return;
        }
        t.rest_ps = total % step;
        let c = t.count as u64 + total / step;
        if c > period {
            t.pending = true;
        }
        t.count = (c % (period + 1)) as u32;
    }
    fn irq_pending(&mut self) -> u32 {
        let mut lines = ALWAYS;
        for n in 1..4 {
            self.irq_timer_update(n);
            lines |= (self.timers[n].pending as u32) << n;
        }
        lines & self.sprv[0x4800]
    }
    pub(crate) fn irq_spr_read(&mut self, s: u32) -> Option<u32> {
        if self.irq.as_ref()?.stall.contains(&s) {
            elog!(self, "read of SPR {}: the CPU stops (bench option)", crate::regnames::Label(s));
            self.stop_reason = STOP_FAULT;
            return Some(0);
        }
        match s {
            0x480c => {
                let (pending, route) = (self.irq_pending(), self.sprv[0x4804]);
                let served = serving(self.irq.as_ref()?.entries.iter().map(|e| e.vector));
                Some(number(pending, route) | served)
            }
            0x18 => Some(self.sprv[0x18] & !0x600 | (self.f as u32) << 9 | (self.cy as u32) << 10),
            _ => None,
        }
    }
    /// One millisecond in pieces of 16 cycles, with an interrupt check after each.
    pub(crate) fn irq_slice(&mut self, end: u64) {
        while self.cycles < end && self.stop_reason == RUNNING {
            self.run((self.cycles + 16).min(end));
            let place = 1u64 << (self.pc >> 10 & 63);
            if let Some(q) = self.irq.as_mut().filter(|q| q.entries.is_empty()) {
                q.places |= place;
            }
            self.irq_deliver();
        }
    }
    fn irq_deliver(&mut self) {
        let sr = self.sprv[0x18];
        if sr & 6 == 0 || self.stop_reason != RUNNING || self.irq.as_ref().map_or(true, |q| q.never) {
            return;
        }
        let (pending, route) = (self.irq_pending(), self.sprv[0x4804]);
        let q = self.irq.as_ref().unwrap();
        let busy = |v: u32| q.entries.iter().any(|e| e.vector == v);
        let low = pending & !route != 0 && sr & 2 != 0 && (q.nopreempt || q.entries.is_empty());
        let high = pending & route != 0 && sr & 4 != 0 && (q.nopreempt || !busy(0x80));
        let vector = if high && !(q.nopreempt && low) {
            0x80
        } else if low {
            0x50
        } else {
            return;
        };
        if sr & 0x4000 == 0 {
            elog!(self, "interrupt for vector {:02x} with bit 14 of SPR CPU_SR (0018) clear: it goes to the BootROM; stopping", vector);
            self.stop_reason = STOP_FAULT;
            return;
        }
        let (regs, flags) = (self.r, (self.f, self.cy));
        let q = self.irq.as_mut().unwrap();
        q.draws = q.draws.wrapping_mul(1664525).wrapping_add(1013904223);
        self.cycles += entry_cycles(q.places, self.dma_busy, q.draws >> 4);
        q.places = 0;
        q.entries.push(Entry { vector, regs, sr18: sr, flags });
        let own = if vector == 0x50 { 2 } else { 4 };
        let (cleared, otherset) = (if q.nopreempt { 6 } else { own }, q.otherset);
        self.sprv[0x40] = self.pc;
        self.sprv[0x18] = sr & !cleared;
        if otherset && vector == 0x80 {
            self.r = [0; 32];
        }
        self.pc = self.vector_slot(vector, "interrupt").0;
    }
    /// l.rfe: the registers and flags the program goes on with, given the handler's.
    pub(crate) fn irq_rfe(&mut self, r: [u32; 32], flags: (bool, bool)) -> ([u32; 32], (bool, bool)) {
        let q = self.irq.as_mut().unwrap();
        let Some(e) = q.entries.pop() else { return (r, flags) };
        let mut regs = r;
        if e.vector == 0x80 && !q.nobank {
            for n in (0..32).filter(|n| KEPT_BY_80 >> n & 1 != 0) {
                regs[n] = e.regs[n];
            }
        }
        let flags = if q.noflags { flags } else { e.flags };
        self.sprv[0x18] = e.sr18;
        (regs, flags)
    }
}
