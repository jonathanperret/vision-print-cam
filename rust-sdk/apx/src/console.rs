//! The console: the log that the USB debug link reads (`apxd logs`), copied on the UART, which the emulator prints.
#[cfg(not(feature = "log-keep"))]
pub use jt5295::console::Console;
pub use jt5295::console::flush;

/// `fmt::Write` over the console. [`println!`](crate::println) is the usual way in.
#[cfg(feature = "log-keep")]
pub struct Console;
#[cfg(feature = "log-keep")]
impl core::fmt::Write for Console {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        s.bytes().for_each(keep::byte);
        Ok(())
    }
}

#[cfg(feature = "log-keep")]
pub use keep::{saved, unsaved};

/// Each line with the seconds since the start before it, and the newest 16 KB kept for the program to take (and write on the
/// card, say). Only what goes through [`Console`] is here, not the drivers' own messages.
#[cfg(feature = "log-keep")]
mod keep {
    use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

    const SIZE: usize = 16 * 1024;
    static mut RING: [u8; SIZE] = [0; SIZE];
    /// Bytes ever written and ever taken.
    static IN: AtomicUsize = AtomicUsize::new(0);
    static OUT: AtomicUsize = AtomicUsize::new(0);
    static MID_LINE: AtomicBool = AtomicBool::new(false);

    fn out(b: u8) {
        jt5295::console::write(&[b]);
        let at = IN.load(Relaxed).wrapping_add(1);
        // SAFETY: one core, no interrupts; no reference to the ring is held across a print.
        unsafe { (*&raw mut RING)[at.wrapping_sub(1) % SIZE] = b };
        IN.store(at, Relaxed);
        if at.wrapping_sub(OUT.load(Relaxed)) > SIZE {
            OUT.store(at.wrapping_sub(SIZE), Relaxed);
        }
    }

    pub(super) fn byte(b: u8) {
        if !MID_LINE.load(Relaxed) {
            let mut ms = crate::time::ms() as u64;
            let mut digits = [0u8; 16];
            let mut i = digits.len();
            // at least "0.000"
            for n in 0.. {
                if n == 3 {
                    i -= 1;
                    digits[i] = b'.';
                }
                i -= 1;
                digits[i] = b'0' + (ms % 10) as u8;
                ms /= 10;
                if ms == 0 && n >= 3 {
                    break;
                }
            }
            digits[i..].iter().for_each(|&d| out(d));
            out(b' ');
        }
        MID_LINE.store(b != b'\n', Relaxed);
        out(b);
    }

    /// The oldest bytes not yet taken, as far as they lie in one piece (call again for the rest).
    pub fn unsaved() -> &'static [u8] {
        let (from, to) = (OUT.load(Relaxed), IN.load(Relaxed));
        let at = from % SIZE;
        // SAFETY: as above; the caller is done with it before it prints anything.
        unsafe { &(&(*&raw const RING))[at..at + to.wrapping_sub(from).min(SIZE - at)] }
    }
    /// `n` bytes of [`unsaved`] are kept.
    pub fn saved(n: usize) {
        OUT.store(OUT.load(Relaxed).wrapping_add(n), Relaxed);
    }
}

/// Prints a line on the console.
#[macro_export]
macro_rules! println {
    ($($arg:tt)*) => {{
        use core::fmt::Write as _;
        let _ = writeln!($crate::console::Console, $($arg)*);
    }};
}
