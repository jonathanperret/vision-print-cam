//! The microphone: mono, 16 bits, at 16 or 32 kHz. Feature `mic`. Ran on the camera (32 kHz, as a webcam; the 16 kHz setting not yet).
//!
//! ```ignore
//! let mut mic = Mic::take().unwrap();
//! mic.start(16_000)?;
//! loop {
//!     apx::service();
//!     let n = mic.read(&mut samples);        // whatever has been recorded since the last call
//! }
//! mic.finish();                              // waits for the block being filled, then stops; read the rest
//! ```
//! The driver, [`jt5295::audio::microphone`], says how the sound comes and how often `apx::service` or another wait must run. The rate of
//! the 16000 Hz setting was measured on another board, so [`rate`](jt5295::audio::microphone::Mic::rate) measures it while recording.
//!
//! **Memory:** a 64 KB buffer from the heap, as long as the `Mic` exists. **With the rest:** runs beside the capture, the codec, the card and the
//! speaker. Not beside the printer: a job blocks for seconds. One [`Mic`].
use core::alloc::Layout;
use core::ops::{Deref, DerefMut};
pub use jt5295::audio::microphone::MicError;
use jt5295::audio::microphone::{self, Ring};

/// The microphone; what it does is in [`microphone::Mic`].
pub struct Mic {
    driver: microphone::Mic,
    ring: *mut Ring,
}

impl Mic {
    /// The one `Mic`; `None` while another exists, or if the heap has no room for its buffer. Touches no register.
    pub fn take() -> Option<Mic> {
        // SAFETY: the layout has a size; zeros are a Ring; it is freed only once the driver has stopped.
        unsafe {
            let ring = alloc::alloc::alloc_zeroed(Layout::new::<Ring>()).cast::<Ring>();
            if ring.is_null() {
                return None;
            }
            let driver = microphone::Mic::take(ring);
            if driver.is_none() {
                alloc::alloc::dealloc(ring.cast(), Layout::new::<Ring>());
            }
            driver.map(|driver| Mic { driver, ring })
        }
    }
}

impl Deref for Mic {
    type Target = microphone::Mic;
    fn deref(&self) -> &microphone::Mic {
        &self.driver
    }
}
impl DerefMut for Mic {
    fn deref_mut(&mut self) -> &mut microphone::Mic {
        &mut self.driver
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        self.driver.stop();
        // SAFETY: allocated by `take`; the DMA has stopped, and nothing reads the ring after this.
        unsafe { alloc::alloc::dealloc(self.ring.cast(), Layout::new::<Ring>()) }
    }
}
