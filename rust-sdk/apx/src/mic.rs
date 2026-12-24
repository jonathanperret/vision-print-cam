//! The microphone: mono, 16 bits, at 16 or 32 kHz. Feature `mic`; the program's Makefile builds the SDK's `audio.c` (the shared audio clock
//! and analog stage). Ran on the camera (32 kHz, as a webcam; the 16 kHz setting not yet).
//!
//! ```ignore
//! let mut mic = Mic::take().unwrap();
//! mic.start(16_000)?;
//! loop {
//!     apx::service();
//!     let n = mic.read(&mut samples);        // whatever has been recorded since the last call
//! }
//! mic.finish();                              // waits for the block being filled, then stops; read the rest
//! ```
//! The DMA fills a ring of eight blocks, and sound comes out a block at a time: at 16 kHz blocks of 4096 samples (a quarter of a
//! second, 1.8 s can wait before the oldest is dropped), at 32 kHz blocks of 1024 (32 ms, for a webcam). [`lost`](Mic::lost) counts
//! what was dropped. The next block is given to the DMA when the current one is half full, from a poll the SDK runs inside its own
//! waits (card, camera, codec, `apx::service`): the program must not go longer than half a block without one of these (125 ms at
//! 16 kHz, 16 ms at 32 kHz), or some sound is lost.
//!
//! The sequence is the SDK's `microphone.c`, and this camera's firmware writes the same values (0x0202c300..0x0202c660), with the next
//! block programmed at the half-full event as it does. **The rate of the SDK's "16000 Hz" setting was measured on another board**, so
//! [`rate`](Mic::rate) measures it while recording. No pin is involved.
//!
//! **Memory:** a 64 KB buffer, from the heap, taken with the `Mic` and kept. **With the rest:** runs beside the capture, the codec, the card and the speaker.
//! Not beside the printer: a job blocks for seconds. One [`Mic`].
use crate::spr::{clear, read, set, write};
use crate::{sys, time::Instant, time::TICK_HZ};
use core::alloc::Layout;
use core::sync::atomic::{AtomicBool, AtomicPtr, Ordering::Relaxed};

/// The longest block.
const BLOCK: usize = 4096;
const BLOCKS: usize = 8;

#[repr(C, align(32))]
struct Ring([i16; BLOCK * BLOCKS]);
static RING: AtomicPtr<Ring> = AtomicPtr::new(core::ptr::null_mut());

struct State {
    /// The nominal rate, and the samples of one block at that rate.
    rate: u32,
    block: usize,
    /// The block being filled, and whether the one after it is programmed.
    filling: usize,
    armed: bool,
    /// Blocks filled since the start, blocks read or dropped, samples read of the next one.
    filled: u32,
    taken: u32,
    offset: usize,
    lost: u32,
    /// Ticks at the first and at the latest full block, for the rate; `timed` blocks between them.
    first: u32,
    last: u32,
    timed: u32,
}

static mut STATE: State = State { rate: 16_000, block: BLOCK, filling: 0, armed: false, filled: 0, taken: 0, offset: 0, lost: 0, first: 0, last: 0, timed: 0 };
static TAKEN: AtomicBool = AtomicBool::new(false);
static RUNNING: AtomicBool = AtomicBool::new(false);
static mut SAVED_ANALOG: u32 = 0;
/// The recording block's settings, as they were before the first start.
const SETTINGS: [u32; 6] = [0x9100, 0x9104, 0x9110, 0x9118, 0x911c, 0x9120];
static mut SAVED: [u32; 6] = [0; 6];

fn state() -> &'static mut State {
    // SAFETY: one thread and no interrupts; no reference is held across a call that could poll.
    unsafe { &mut *&raw mut STATE }
}
fn block(n: usize) -> *mut i16 {
    unsafe { RING.load(Relaxed).cast::<i16>().add(n * BLOCK) }
}

/// The microphone's analog stage (its own function: the register's address stays a constant in the listing).
#[inline(never)]
fn analog_on() {
    set(0x886c, 0x3c1f);
}

/// Gives block `n` to the DMA (9108, 910c, then 9100 bit 3, which takes them).
#[inline(never)]
fn program(n: usize) {
    let (b, len) = (block(n), state().block);
    unsafe { sys::apx_dma_invalidate(b.cast(), 2 * len) };
    write(0x9108, b as u32);
    write(0x910c, (len * 2 / 4 - 1) as u32);
    clear(0x9100, 8);
    set(0x9100, 4);
    set(0x9100, 8);
}

#[inline(never)]
fn halt() {
    write(0x9114, 0xf00);
    clear(0x9100, 15);
    clear(0x9118, 9);
    write(0x9108, 0);
    write(0x910c, 0);
}

/// Starts filling block `n`, from a stopped DMA.
#[inline(never)]
fn go(n: usize) {
    clear(0x9100, 1 | 4 | 8);
    write(0x9114, 0xf00);
    program(n);
    set(0x9100, 1);
    write(0x9114, 0x30000);
}

#[inline(never)]
fn poll() {
    if !RUNNING.load(Relaxed) {
        return;
    }
    let mut status = read(0x9114);
    if status & 3 == 0 {
        return;
    }
    if status & 1 != 0 {
        let s = state();
        unsafe { sys::apx_dma_invalidate(block(s.filling).cast(), 2 * s.block) };
        s.filled += 1;
        let now = crate::time::ticks();
        if s.timed == 0 {
            s.first = now;
        }
        s.last = now;
        s.timed += 1;
        let next = (s.filling + 1) % BLOCKS;
        s.filling = next;
        if s.armed {
            s.armed = false;
            write(0x9114, status & 0x30000 | 0x100);
            status = read(0x9114);
        } else {
            // the DMA has stopped: a gap in the sound, and the rate is measured afresh
            s.lost += 1;
            s.timed = 0;
            go(next);
            return;
        }
        // Keep the block being filled and the next one free of unread sound.
        while s.filled - s.taken > BLOCKS as u32 - 2 {
            s.taken += 1;
            s.offset = 0;
            s.lost += 1;
        }
    }
    if status & 2 != 0 && !state().armed {
        program((state().filling + 1) % BLOCKS);
        write(0x9114, status & 0x30000 | 0x200);
        state().armed = true;
    }
}

/// The SDK calls this from every one of its waits (`watchdog.c`, whose own is weak and empty).
#[unsafe(no_mangle)]
pub extern "C" fn apx_mic_poll() {
    poll();
}

/// Stops, if recording. (Its symbol carries the module's name, as the register checks need: ../tools/rust_writes.py.)
#[inline(never)]
fn off() {
    if RUNNING.load(Relaxed) {
        RUNNING.store(false, Relaxed);
        halt();
        // SAFETY: saved by start, on the one thread.
        for (register, was) in SETTINGS.into_iter().zip(unsafe { SAVED }) {
            // without the bits that enable: nothing is to start again
            write(register, was & !match register { 0x9100 => 15, 0x9118 => 9, _ => 0 });
        }
        write(0x886c, read(0x886c) & !0x3c1f | unsafe { SAVED_ANALOG } & 0x3c1f);
    }
}

/// Before power-off or a return to the loader (weak in `runtime.c`).
#[unsafe(no_mangle)]
pub extern "C" fn apx_mic_shutdown() {
    off();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MicError {
    /// The audio clock and analog stage did not start (`apx_audio_init`).
    Audio,
    /// Not 16000 or 32000.
    Rate,
    /// The block did not become ready.
    Timeout,
}

/// The microphone.
pub struct Mic(());

impl Mic {
    /// The one `Mic`; `None` while another exists, or if the heap has no room for its buffer. Touches no register.
    pub fn take() -> Option<Mic> {
        if TAKEN.load(Relaxed) {
            return None;
        }
        // SAFETY: the layout has a size; zeros are a Ring.
        let ring = unsafe { alloc::alloc::alloc_zeroed(Layout::new::<Ring>()) };
        if ring.is_null() {
            return None;
        }
        RING.store(ring.cast(), Relaxed);
        TAKEN.store(true, Relaxed);
        Some(Mic(()))
    }

    /// Records from now on, at 16000 or 32000 samples a second. The first samples carry the analog stage's settling: a step that dies away in a few ms.
    #[inline(never)]
    pub fn start(&mut self, rate: u32) -> Result<(), MicError> {
        self.stop();
        // board.h's APX_MIC_CONTROL_* at 144 MHz
        let (control, block) = match rate {
            16_000 => (0x0017_4000, BLOCK),
            32_000 => (0x000b_4000, 1024),
            _ => return Err(MicError::Rate),
        };
        if unsafe { sys::apx_audio_init() } != 0 {
            return Err(MicError::Audio);
        }
        // SAFETY: on the one thread, with the microphone stopped.
        unsafe {
            SAVED_ANALOG = read(0x886c);
            SAVED = SETTINGS.map(read);
        }
        *state() = State { rate, block, filling: 0, armed: false, filled: 0, taken: 0, offset: 0, lost: 0, first: 0, last: 0, timed: 0 };
        clear(0x4800, 1 << 18); // the interrupt stays masked
        halt();
        analog_on();
        // microphone.c's values: the rate, gains 5, the filter registers
        write(0x9100, control);
        write(0x9104, 0x007c_0002);
        write(0x9110, 0x780a_0005);
        write(0x9118, 0x5550_0000);
        write(0x9114, 0x4000_0000);
        write(0x911c, 0x4000_3000);
        write(0x9120, 0x0100_7800);
        write(0x9118, 0x5553_330f);
        set(0x9100, 2);
        program(0);
        write(0x9114, read(0x9114) | 0x8000_0000);
        let from = Instant::now();
        while read(0x9114) & 4 == 0 {
            if from.ticks_since() > TICK_HZ / 100 {
                halt();
                return Err(MicError::Timeout);
            }
            unsafe { sys::apx_maintenance() };
        }
        write(0x9114, 0x400);
        set(0x9100, 1);
        write(0x9114, 0x30000);
        RUNNING.store(true, Relaxed);
        Ok(())
    }

    /// Lets the block being filled come to its end (at most a block's time, in which the program waits), then stops: what was said
    /// up to now can then be [read](Self::read).
    pub fn finish(&mut self) {
        if RUNNING.load(Relaxed) {
            let (filled, from) = (state().filled, Instant::now());
            while state().filled == filled && from.ticks_since() < TICK_HZ / 2 {
                crate::service();
                poll();
            }
        }
        self.stop();
    }

    /// Stops at once. Full blocks can still be read; the one being filled is dropped.
    pub fn stop(&mut self) {
        off();
    }

    /// Samples ready to be [read](Self::read).
    pub fn available(&self) -> usize {
        poll();
        let s = state();
        ((s.filled - s.taken) as usize * s.block).saturating_sub(s.offset)
    }

    /// Takes up to `out.len()` recorded samples; returns how many.
    pub fn read(&mut self, out: &mut [i16]) -> usize {
        poll();
        let s = state();
        let mut n = 0;
        while n < out.len() && s.taken != s.filled {
            let from = block(s.taken as usize % BLOCKS);
            let count = (s.block - s.offset).min(out.len() - n);
            // SAFETY: a filled block, which the DMA does not have; `poll` invalidated it.
            out[n..n + count].copy_from_slice(unsafe { core::slice::from_raw_parts(from.add(s.offset), count) });
            n += count;
            s.offset += count;
            if s.offset == s.block {
                s.offset = 0;
                s.taken += 1;
            }
        }
        n
    }

    /// Blocks dropped since the start: the program was away too long, or did not read in time.
    pub fn lost(&self) -> u32 {
        state().lost
    }

    /// Samples per second, measured over the blocks filled so far; the nominal rate until two seconds have been heard, or if the
    /// measure is far off.
    pub fn rate(&self) -> u32 {
        let s = state();
        let heard = (s.timed.saturating_sub(1)) as u64 * s.block as u64;
        if heard < 2 * s.rate as u64 {
            return s.rate;
        }
        let ticks = s.last.wrapping_sub(s.first).max(1) as u64;
        let measured = (heard * TICK_HZ as u64 + ticks / 2) / ticks;
        if (s.rate as u64 / 2..s.rate as u64 * 2).contains(&measured) { measured as u32 } else { s.rate }
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        self.stop();
        TAKEN.store(false, Relaxed);
    }
}
