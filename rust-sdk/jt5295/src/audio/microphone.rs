//! The microphone: mono, 16 bits, at 16 or 32 kHz.
//!
//! The DMA fills a ring of eight blocks, and sound comes out a block at a time: at 16 kHz blocks of 4096 samples (a quarter of a second,
//! 1.8 s can wait before the oldest is dropped), at 32 kHz blocks of 1024 (32 ms, for a webcam). The next block is given to the DMA when
//! the current one is half full, from [`service::poll`]: this must run at least every half block (125 ms at 16 kHz, 16 ms at 32 kHz), or some
//! sound is lost.
//!
//! The registers get what the stock firmware writes (0x0202c300 to 0x0202c6e0), but for the rate's setting: its 32000 (0x0015_4000) has
//! another divider than the one measured to give 32 kHz at 144 MHz. No pin is involved.
//!
//! Ported from `microphone.c` of matu6968's [appotech-sdk](https://github.com/matu6968/appotech-sdk) (the register sequence): MIT licence, ../../../LICENSE-appotech-sdk.
use super::{NoAnswer, start};
use crate::{
    cache,
    global::Global,
    service,
    spr::{clear, read, set, update, write},
    time::{self, Deadline, HZ},
};

/// The longest block.
const BLOCK: usize = 4096;
const BLOCKS: usize = 8;

/// The DMA's memory, 64 KB. All zeros is a valid one.
#[repr(C, align(32))]
pub struct Ring([i16; BLOCK * BLOCKS]);
impl Ring {
    pub const NEW: Ring = Ring([0; BLOCK * BLOCKS]);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MicError {
    /// The codec did not answer.
    Audio,
    /// Not 16000 or 32000.
    Rate,
    /// The block did not become ready.
    Timeout,
}
impl From<NoAnswer> for MicError {
    fn from(_: NoAnswer) -> MicError {
        MicError::Audio
    }
}

/// The recording block's settings, put back at the end, less the bits that enable.
const SETTINGS: [(u32, u32); 6] = [(0x9100, 15), (0x9104, 0), (0x9110, 0), (0x9118, 9), (0x911c, 0), (0x9120, 0)];
/// The microphone's analog stage, in 0x886c. Of the bits the stock firmware sets, bit 10 is the screen's reset: not put back.
const ANALOG: u32 = 0x3c1f;
const ANALOG_OURS: u32 = ANALOG & !0x400;

#[derive(Clone, Copy)]
struct State {
    taken: bool,
    running: bool,
    ring: *mut i16,
    /// The nominal rate, and the samples of one block at that rate.
    rate: u32,
    block: usize,
    /// The block being filled, and whether the one after it is programmed.
    filling: usize,
    armed: bool,
    /// Blocks filled since the start, blocks read or dropped, samples read of the next one.
    filled: u32,
    read: u32,
    offset: usize,
    lost: u32,
    /// Ticks at the first and at the latest full block, for the rate; `timed` blocks between them.
    first: u32,
    last: u32,
    timed: u32,
    settings: [u32; 6],
    analog: u32,
}
impl State {
    const NEW: State = State {
        taken: false, running: false, ring: core::ptr::null_mut(), rate: 16_000, block: BLOCK, filling: 0, armed: false, filled: 0, read: 0, offset: 0,
        lost: 0, first: 0, last: 0, timed: 0, settings: [0; 6], analog: 0,
    };
    fn at(&self, n: usize) -> *mut i16 {
        self.ring.wrapping_add(n * BLOCK)
    }
    /// Gives block `n` to the DMA; 0x9100 bit 3 makes it take the address and the length. (Stock 0x0202c504.)
    fn give(&self, n: usize) {
        let b = self.at(n) as u32;
        cache::invalidate(b, 2 * self.block);
        write(0x9108, b);
        write(0x910c, self.block as u32 / 2 - 1);
        clear(0x9100, 8);
        set(0x9100, 4);
        set(0x9100, 8);
    }
    fn poll(&mut self) {
        if !self.running {
            return;
        }
        let mut status = read(0x9114);
        if status & 1 != 0 {
            // a block is full
            cache::invalidate(self.at(self.filling) as u32, 2 * self.block);
            self.filled += 1;
            self.last = time::ticks();
            if self.timed == 0 {
                self.first = self.last;
            }
            self.timed += 1;
            self.filling = (self.filling + 1) % BLOCKS;
            if self.armed {
                self.armed = false;
                write(0x9114, status & 0x30000 | 0x100);
                status = read(0x9114);
            } else {
                // the DMA has stopped: a gap in the sound, and the rate is measured afresh
                self.lost += 1;
                self.timed = 0;
                clear(0x9100, 1 | 4 | 8);
                write(0x9114, 0xf00);
                self.give(self.filling);
                self.go();
                return;
            }
            // Keep the block being filled and the next one free of unread sound.
            while self.filled - self.read > BLOCKS as u32 - 2 {
                self.read += 1;
                self.offset = 0;
                self.lost += 1;
            }
        }
        if status & 2 != 0 && !self.armed {
            // half full: the next one
            self.give((self.filling + 1) % BLOCKS);
            write(0x9114, status & 0x30000 | 0x200);
            self.armed = true;
        }
    }
    fn go(&self) {
        set(0x9100, 1);
        write(0x9114, 0x30000);
    }
}
static STATE: Global<State> = Global::new(State::NEW);

/// Stock 0x0202c388.
fn halt() {
    write(0x9114, 0xf00);
    clear(0x9100, 1);
    clear(0x9100, 14);
    clear(0x9118, 9);
    write(0x9114, 0xf00);
    write(0x9108, 0);
    write(0x910c, 0);
}
fn poll() {
    STATE.with(|s| s.poll())
}
pub(super) fn off() {
    STATE.with(|s| {
        if s.running {
            s.running = false;
            halt();
            for ((register, enable), was) in SETTINGS.into_iter().zip(s.settings) {
                write(register, was & !enable);
            }
            update(0x886c, ANALOG_OURS, s.analog);
        }
    })
}

/// The microphone.
pub struct Mic(());

impl Mic {
    /// The one `Mic`; `None` while another exists. Touches no register.
    ///
    /// # Safety
    /// `ring` is the microphone's alone until the `Mic` is dropped.
    pub unsafe fn take(ring: *mut Ring) -> Option<Mic> {
        STATE.with(|s| {
            if s.taken || ring.is_null() {
                return None;
            }
            *s = State { taken: true, ring: ring.cast(), ..State::NEW };
            Some(Mic(()))
        })
    }

    /// Records from now on, at 16000 or 32000 samples a second. The first samples carry the analog stage's settling: a step that dies away
    /// in a few ms.
    pub fn start(&mut self, rate: u32) -> Result<(), MicError> {
        off();
        let (control, block) = match rate {
            16_000 => (0x0017_4000, BLOCK),
            32_000 => (0x000b_4000, 1024),
            _ => return Err(MicError::Rate),
        };
        start()?;
        service::on_poll(poll);
        STATE.with(|s| {
            *s = State { taken: true, ring: s.ring, rate, block, settings: SETTINGS.map(|(r, _)| read(r)), analog: read(0x886c), ..State::NEW };
            // from here on `off` puts all this back
            s.running = true;
            halt();
            set(0x886c, 0x1000);
            set(0x886c, ANALOG);
            write(0x9100, control);
            write(0x9104, 0x007c_0002);
            write(0x9110, 0x780a_0005); // four gains of 5, here and in 9118
            write(0x9118, 0x5550_0000);
            write(0x9114, 0x4000_0000);
            write(0x911c, 0x4000_3000);
            write(0x9120, 0x0100_7800);
            write(0x9118, 0x5553_330f);
            set(0x9100, 2);
            s.give(0);
            set(0x9114, 0x8000_0000);
        });
        if !time::wait_while(time::ms(10), || read(0x9114) & 4 == 0) {
            off();
            return Err(MicError::Timeout);
        }
        write(0x9114, 0x400);
        STATE.with(|s| s.go());
        Ok(())
    }

    /// Lets the block being filled come to its end (at most a block's time, in which the program waits), then stops: what was said
    /// up to now can then be [read](Self::read).
    pub fn finish(&mut self) {
        let (running, filled) = STATE.with(|s| (s.running, s.filled));
        let end = Deadline::after_ticks(HZ / 2);
        while running && STATE.with(|s| s.filled) == filled && !end.passed() {
            service::poll();
            service::waiting();
        }
        off();
    }

    /// Stops at once. Full blocks can still be read; the one being filled is dropped.
    pub fn stop(&mut self) {
        off();
    }

    /// Samples ready to be [read](Self::read).
    pub fn available(&self) -> usize {
        STATE.with(|s| {
            s.poll();
            ((s.filled - s.read) as usize * s.block).saturating_sub(s.offset)
        })
    }

    /// Takes up to `out.len()` recorded samples; returns how many.
    pub fn read(&mut self, out: &mut [i16]) -> usize {
        STATE.with(|s| {
            s.poll();
            let mut n = 0;
            while n < out.len() && s.read != s.filled {
                let count = (s.block - s.offset).min(out.len() - n);
                // SAFETY: a full block, which the DMA does not have; `poll` invalidated it.
                let from = unsafe { core::slice::from_raw_parts(s.at(s.read as usize % BLOCKS).add(s.offset), count) };
                out[n..n + count].copy_from_slice(from);
                n += count;
                s.offset += count;
                if s.offset == s.block {
                    s.offset = 0;
                    s.read += 1;
                }
            }
            n
        })
    }

    /// Blocks dropped since the start: the program was away too long, or did not read in time.
    pub fn lost(&self) -> u32 {
        STATE.with(|s| s.lost)
    }

    /// Samples per second, measured over the blocks filled so far; the nominal rate until two seconds have been heard, or if the
    /// measure is far off.
    pub fn rate(&self) -> u32 {
        STATE.with(|s| {
            let heard = s.timed.saturating_sub(1) as u64 * s.block as u64;
            if heard < 2 * s.rate as u64 {
                return s.rate;
            }
            let ticks = s.last.wrapping_sub(s.first).max(1) as u64;
            let measured = (heard * HZ as u64 + ticks / 2) / ticks;
            if (s.rate as u64 / 2..s.rate as u64 * 2).contains(&measured) { measured as u32 } else { s.rate }
        })
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        off();
        STATE.with(|s| s.taken = false);
    }
}
