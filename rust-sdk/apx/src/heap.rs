//! Rust's heap over picolibc's `malloc`, which takes its memory from the SDK's `sbrk` (a fixed area of `APX_HEAP_SIZE` bytes in the
//! RAM (apx.ld), its size set by the linker command). Counts what is in use, for the program to show.
use core::alloc::{GlobalAlloc, Layout};
use core::ffi::c_void;
use core::sync::atomic::{AtomicU32, Ordering};

unsafe extern "C" {
    fn malloc(size: usize) -> *mut c_void;
    fn memalign(align: usize, size: usize) -> *mut c_void;
    fn free(p: *mut c_void);
}

static IN_USE: AtomicU32 = AtomicU32::new(0);
static PEAK: AtomicU32 = AtomicU32::new(0);
static ALLOCATIONS: AtomicU32 = AtomicU32::new(0);
static FAILURES: AtomicU32 = AtomicU32::new(0);

/// Heap figures: bytes requested and not yet freed, the most ever, the number of allocations, and refusals.
#[derive(Clone, Copy, Debug)]
pub struct HeapStats {
    pub in_use: u32,
    pub peak: u32,
    pub allocations: u32,
    pub failures: u32,
}

pub fn stats() -> HeapStats {
    HeapStats {
        in_use: IN_USE.load(Ordering::Relaxed),
        peak: PEAK.load(Ordering::Relaxed),
        allocations: ALLOCATIONS.load(Ordering::Relaxed),
        failures: FAILURES.load(Ordering::Relaxed),
    }
}

struct CHeap;

unsafe impl GlobalAlloc for CHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // picolibc's malloc returns 8-byte aligned blocks.
        let p = unsafe {
            if layout.align() <= 8 { malloc(layout.size()) } else { memalign(layout.align(), layout.size()) }
        } as *mut u8;
        // One core, no interrupts: load and store are enough (the target has no atomic read-modify-write).
        if p.is_null() {
            FAILURES.store(FAILURES.load(Ordering::Relaxed) + 1, Ordering::Relaxed);
        } else {
            let now = IN_USE.load(Ordering::Relaxed) + layout.size() as u32;
            IN_USE.store(now, Ordering::Relaxed);
            if now > PEAK.load(Ordering::Relaxed) {
                PEAK.store(now, Ordering::Relaxed);
            }
            ALLOCATIONS.store(ALLOCATIONS.load(Ordering::Relaxed) + 1, Ordering::Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        IN_USE.store(IN_USE.load(Ordering::Relaxed).wrapping_sub(layout.size() as u32), Ordering::Relaxed);
        unsafe { free(ptr as *mut c_void) }
    }
}

#[global_allocator]
static HEAP: CHeap = CHeap;
