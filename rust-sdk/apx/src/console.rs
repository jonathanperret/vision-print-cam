//! The console: the log that the USB debug link reads (`apxd logs`), copied on the UART, which the emulator prints.
pub use jt5295::console::{Console, flush};

/// Prints a line on the console.
#[macro_export]
macro_rules! println {
    ($($arg:tt)*) => {{
        use core::fmt::Write as _;
        let _ = writeln!($crate::console::Console, $($arg)*);
    }};
}
