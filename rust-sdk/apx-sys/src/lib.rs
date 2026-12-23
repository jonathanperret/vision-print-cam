//! Raw declarations of the C SDK, as bindgen writes them (`../bindgen.sh > src/bindings.rs`, bindgen-cli 0.73.2, libclang 18).
//!
//! The headers are read with clang's i386 target, which lays structures out as GCC does for or1k (32-bit, little endian, 64-bit
//! integers aligned to 4). The size and offset assertions bindgen adds are compiled for the camera target, so a layout that
//! disagreed would fail the build. `static inline` helpers of the headers are not here; `apx` has Rust versions of the ones it needs.
#![no_std]
#![allow(non_camel_case_types, non_upper_case_globals, non_snake_case, dead_code, clippy::all)]
include!("bindings.rs");

/// The SPI flash, read side only (`../bindgen-devices.sh`; appotech-sdk `spi.h`).
#[cfg(feature = "flash")]
pub mod flash {
    include!("flash.rs");
}
/// The memory card: the SDK's storage layer and FatFs, without formatting (`../bindgen-devices.sh`; appotech-sdk `storage.h`, `ff.h`).
#[cfg(feature = "card")]
pub mod card {
    include!("card.rs");
}
/// The two image sensors and the capture block: photo-print's `sensor_stock.h`, `capture_stock.h`, `photo.h` (`../bindgen-devices.sh`).
#[cfg(feature = "camera")]
pub mod camera {
    include!("camera.rs");
}
/// The thermal printer: photo-print's `printer_stock.h` (`../bindgen-devices.sh`).
#[cfg(feature = "printer")]
pub mod printer {
    include!("printer.rs");
}
