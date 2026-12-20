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
            unsafe { putchar(b as i32) };
        }
        Ok(())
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
