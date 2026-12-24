//! The camera's 2 MiB SPI flash, **read only**. It holds the camera's own firmware; the driver has no way to change it.
use core::ops::Range;
pub use jt5295::flash::{Error as FlashError, Flash, SIZE};

/// Where the stock firmware's application starts (AGENTS.md); it is loaded to RAM 0x02000000 at power-on.
pub const STOCK_APPLICATION: Range<u32> = 0x2200..0x2200 + 994 * 512;
