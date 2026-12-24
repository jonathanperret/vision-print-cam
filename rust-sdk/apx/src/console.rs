//! The console: picolibc's stdout, which the SDK sends to the USB log ring (`tools/apxd.py logs`) and mirrors on the UART.
use core::fmt;

unsafe extern "C" {
    fn putchar(c: i32) -> i32;
}

/// `fmt::Write` over the console. [`println!`](crate::println) is the usual way in.
pub struct Console;

impl fmt::Write for Console {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            #[cfg(feature = "log-keep")]
            keep::byte(b);
            #[cfg(not(feature = "log-keep"))]
            unsafe {
                putchar(b as i32);
            }
        }
        Ok(())
    }
}

#[cfg(feature = "log-keep")]
pub use keep::{saved, unsaved};

/// Each line with the seconds since the start before it, and the newest 16 KB kept for the program to take (and write on the
/// card, say). Only what goes through [`Console`] is here, not the C code's own messages.
#[cfg(feature = "log-keep")]
mod keep {
    use super::putchar;
    use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

    const SIZE: usize = 16 * 1024;
    static mut RING: [u8; SIZE] = [0; SIZE];
    /// Bytes ever written and ever taken.
    static IN: AtomicUsize = AtomicUsize::new(0);
    static OUT: AtomicUsize = AtomicUsize::new(0);
    static MID_LINE: AtomicBool = AtomicBool::new(false);

    fn out(b: u8) {
        unsafe { putchar(b as i32) };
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

/// Waits (at most about 20 ms) until the UART has sent what is queued.
pub fn flush() {
    let mut info: crate::sys::apx_uart_info = unsafe { core::mem::zeroed() };
    for _ in 0..20_000 {
        unsafe {
            crate::sys::apx_uart_get_info(&mut info);
            if info.tx_queued == 0 {
                return;
            }
            crate::sys::apx_uart_poll();
            crate::sys::apx_maintenance();
        }
    }
}

/// Prints a line on the console (USB log and UART).
#[macro_export]
macro_rules! println {
    ($($arg:tt)*) => {{
        use core::fmt::Write as _;
        let _ = writeln!($crate::console::Console, $($arg)*);
    }};
}
