//! Where the image sits in RAM, from symbols of the linker script (`demo/demo.ld`; a program linked with another script must
//! define the same names).
unsafe extern "C" {
    static __runtime_used_end: u8;
    static __heap_start: u8;
    static __heap_end: u8;
    static __rust_code_start: u8;
    static __rust_code_end: u8;
    static __extra_ram_start: u8;
    static __screen_buffer_end: u8;
}

/// Byte counts of the regions of a RAM image.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    /// The 128 KiB runtime window at 0x02180000: start-up, SDK core, picolibc, data, the heap.
    pub runtime_used: u32,
    pub heap: u32,
    /// Rust code and constants (in the 768 KiB bank at 0x02220000).
    pub rust_code: u32,
    /// All of the 768 KiB bank in use: SDK UART/USB/audio code, Rust code, buffers.
    pub extra_used: u32,
}

pub fn layout() -> Layout {
    let a = |s: &u8| s as *const u8 as u32;
    unsafe {
        Layout {
            runtime_used: a(&__runtime_used_end) - 0x0218_0000,
            heap: a(&__heap_end) - a(&__heap_start),
            rust_code: a(&__rust_code_end) - a(&__rust_code_start),
            extra_used: a(&__screen_buffer_end) - a(&__extra_ram_start),
        }
    }
}
