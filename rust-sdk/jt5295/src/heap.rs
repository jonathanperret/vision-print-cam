//! The heap: what the program leaves of the RAM (`__heap_start` to `__heap_end` of the linker script). Free blocks are in a list by address,
//! neighbours are joined, the first that is big enough is taken.
use crate::global::Global;
use core::alloc::{GlobalAlloc, Layout};
use core::ptr::null_mut;

/// Bytes in use, the most ever, allocations, refusals.
#[derive(Clone, Copy, Debug)]
pub struct Stats {
    pub in_use: u32,
    pub peak: u32,
    pub allocations: u32,
    pub failures: u32,
}

/// The start of a free block. Sizes and addresses are multiples of 8.
struct Free {
    size: usize,
    next: *mut Free,
}
const UNIT: usize = size_of::<Free>();
const _: () = assert!(UNIT == 8);

pub struct Heap {
    first: *mut Free,
    stats: Stats,
}
impl Heap {
    pub const EMPTY: Heap = Heap { first: null_mut(), stats: Stats { in_use: 0, peak: 0, allocations: 0, failures: 0 } };

    fn size(layout: Layout) -> usize {
        layout.size().max(1).next_multiple_of(UNIT)
    }
    /// # Safety
    /// `start..start + size` is nobody else's, and both are multiples of 8.
    pub unsafe fn add(&mut self, start: *mut u8, size: usize) {
        if size == 0 {
            return;
        }
        unsafe {
            let block = start as *mut Free;
            let (mut before, mut after) = (null_mut::<Free>(), self.first);
            while !after.is_null() && after < block {
                (before, after) = (after, (*after).next);
            }
            block.write(Free { size, next: after });
            if !after.is_null() && block as usize + size == after as usize {
                (*block).size += (*after).size;
                (*block).next = (*after).next;
            }
            if before.is_null() {
                self.first = block;
            } else if before as usize + (*before).size == block as usize {
                (*before).size += (*block).size;
                (*before).next = (*block).next;
            } else {
                (*before).next = block;
            }
        }
    }
    fn take(&mut self, layout: Layout) -> *mut u8 {
        let (size, align) = (Self::size(layout), layout.align().max(UNIT));
        let mut link = &raw mut self.first;
        unsafe {
            while !(*link).is_null() {
                let block = *link;
                let (start, end) = (block as usize, block as usize + (*block).size);
                let at = start.next_multiple_of(align);
                if at + size <= end {
                    let mut next = (*block).next;
                    if at + size < end {
                        let rest = (at + size) as *mut Free;
                        rest.write(Free { size: end - at - size, next });
                        next = rest;
                    }
                    if at > start {
                        block.write(Free { size: at - start, next });
                    } else {
                        *link = next;
                    }
                    return at as *mut u8;
                }
                link = &raw mut (*block).next;
            }
        }
        null_mut()
    }
    pub fn allocate(&mut self, layout: Layout) -> *mut u8 {
        let p = self.take(layout);
        if p.is_null() {
            self.stats.failures += 1;
        } else {
            self.stats.allocations += 1;
            self.stats.in_use += layout.size() as u32;
            self.stats.peak = self.stats.peak.max(self.stats.in_use);
        }
        p
    }
    /// # Safety
    /// As `GlobalAlloc::dealloc`.
    pub unsafe fn free(&mut self, p: *mut u8, layout: Layout) {
        self.stats.in_use -= layout.size() as u32;
        unsafe { self.add(p, Self::size(layout)) }
    }
}

static HEAP: Global<Heap> = Global::new(Heap::EMPTY);

pub fn stats() -> Stats {
    HEAP.with(|h| h.stats)
}
#[cfg(feature = "rt")]
pub(crate) fn init() {
    unsafe extern "C" {
        static mut __heap_start: u8;
        static __heap_end: u8;
    }
    let start = &raw mut __heap_start;
    let size = &raw const __heap_end as usize - start as usize;
    HEAP.with(|h| unsafe { h.add(start, size & !7) });
}

struct Allocator;
unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        HEAP.with(|h| h.allocate(layout))
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        HEAP.with(|h| unsafe { h.free(p, layout) })
    }
}
#[cfg(feature = "global-allocator")]
#[global_allocator]
static ALLOCATOR: Allocator = Allocator;
