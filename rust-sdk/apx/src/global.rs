//! State shared between the program and [`crate::service`]. The SDK runs on one core with no interrupts, so a plain cell is
//! enough; `with` must not be re-entered for the same value (nothing in this crate does).
use core::cell::UnsafeCell;

pub(crate) struct Global<T>(UnsafeCell<T>);

// SAFETY: one core, no interrupts, no threads: only one piece of code runs at a time.
unsafe impl<T> Sync for Global<T> {}

impl<T> Global<T> {
    pub(crate) const fn new(value: T) -> Self {
        Global(UnsafeCell::new(value))
    }
    pub(crate) fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        // SAFETY: see above; callers never nest `with` on the same value.
        unsafe { f(&mut *self.0.get()) }
    }
}
