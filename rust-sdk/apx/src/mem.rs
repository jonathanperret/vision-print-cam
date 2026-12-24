//! How much RAM the program takes, from symbols of the linker script (`apx.ld`; a program linked with another script must
//! define the same names).
unsafe extern "C" {
    static __program_start: u8;
    static __program_end: u8;
    static __buffers_start: u8;
    static __more_buffers_start: u8;
    static __more_buffers_end: u8;
    static __heap_start: u8;
    static __heap_end: u8;
}

/// Byte counts.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    /// Code, constants and variables.
    pub program: u32,
    /// The big buffers, without the heap.
    pub buffers: u32,
    pub heap: u32,
}

pub fn layout() -> Layout {
    let a = |s: &u8| s as *const u8 as u32;
    unsafe {
        Layout {
            program: a(&__program_end) - a(&__program_start),
            buffers: a(&__heap_start) - a(&__buffers_start) + a(&__more_buffers_end) - a(&__more_buffers_start),
            heap: a(&__heap_end) - a(&__heap_start),
        }
    }
}
