//! A driver's state. One core, and no interrupts in our programs, so a plain cell is enough. `with` must not be re-entered for the same value:
//! never call `service::poll` or `time::delay_ms` inside it from a driver that is polled there.
use core::cell::UnsafeCell;

pub struct Global<T>(UnsafeCell<T>);

// SAFETY: one core, no interrupts, no threads: only one piece of code runs at a time.
unsafe impl<T> Sync for Global<T> {}

impl<T> Global<T> {
    pub const fn new(value: T) -> Self {
        Global(UnsafeCell::new(value))
    }
    #[inline(always)]
    pub fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        // SAFETY: see above; callers never nest `with` on the same value.
        unsafe { f(&mut *self.0.get()) }
    }
}
impl<T: Copy> Global<T> {
    #[inline(always)]
    pub fn get(&self) -> T {
        unsafe { *self.0.get() }
    }
    #[inline(always)]
    pub fn set(&self, value: T) {
        unsafe { *self.0.get() = value }
    }
}
