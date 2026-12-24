//! The camera's 2 MiB SPI flash, **read only**. It holds the camera's own firmware, and this crate has no way to change it: the SDK's
//! erase and program functions are not declared. The SDK's USB debug link has commands for them in a program that links `spi.c`.
//!
//! The register sequence is the SDK's `spi.c`. Its set-up writes the same registers with the same values as the reader
//! `tools/camdump.py` ran on this camera to dump its flash (twice, identical), so the pins (PA8, PA10, PA11) are known good here.
use crate::sys::flash as sys;
use core::ops::Range;
use core::sync::atomic::{AtomicBool, Ordering};

/// Bytes in the flash.
pub const SIZE: u32 = sys::APX_SPI_CAPACITY;
/// Where the stock firmware's application starts (AGENTS.md); it is loaded to RAM 0x02000000 at power-on.
pub const STOCK_APPLICATION: Range<u32> = 0x2200..0x2200 + 994 * 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlashError {
    /// A [`Flash`] is already open.
    InUse,
    /// The range does not fit in the flash.
    OutOfRange,
    Timeout,
    /// The controller misbehaved, or the chip is not the one this camera has.
    Hardware,
}

fn check(code: i32) -> Result<(), FlashError> {
    match code as u32 {
        sys::apx_spi_error_APX_SPI_OK => Ok(()),
        sys::apx_spi_error_APX_SPI_INVALID => Err(FlashError::OutOfRange),
        sys::apx_spi_error_APX_SPI_TIMEOUT => Err(FlashError::Timeout),
        sys::apx_spi_error_APX_SPI_BUSY => Err(FlashError::InUse),
        _ => Err(FlashError::Hardware),
    }
}

static OPEN: AtomicBool = AtomicBool::new(false);

/// The flash, open for reading. Dropping it puts the controller's registers back.
pub struct Flash(());

impl Flash {
    /// Sets the controller up. Any chip is accepted, as by the stock firmware: this model of camera is not always fitted with the same one.
    pub fn open() -> Result<Flash, FlashError> {
        if OPEN.load(Ordering::Relaxed) {
            return Err(FlashError::InUse);
        }
        check(unsafe { sys::apx_spi_init() })?;
        OPEN.store(true, Ordering::Relaxed);
        Ok(Flash(()))
    }
    /// Fills `out` from `address` on.
    pub fn read(&mut self, address: u32, out: &mut [u8]) -> Result<(), FlashError> {
        if address > SIZE || out.len() > (SIZE - address) as usize {
            return Err(FlashError::OutOfRange);
        }
        check(unsafe { sys::apx_spi_read(address, out.as_mut_ptr().cast(), out.len()) })
    }
    /// The chip's JEDEC number (`0x5e4015` on this project's camera, `0x856015` on another of the same model).
    pub fn jedec(&self) -> u32 {
        let mut info = sys::apx_spi_info { jedec: 0, bytes_read: 0, dma_transfers: 0, timeouts: 0, initialized: 0, status: 0 };
        unsafe { sys::apx_spi_get_info(&mut info) };
        info.jedec
    }
}

impl Drop for Flash {
    fn drop(&mut self) {
        unsafe { sys::apx_spi_shutdown() };
        OPEN.store(false, Ordering::Relaxed);
    }
}
