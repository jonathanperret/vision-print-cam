//! The camera as a USB webcam with microphone: standard video (UVC, motion JPEG, 640 x 480 or 320 x 240) and audio (UAC 1, mono
//! 16-bit, 32 kHz) classes, [`jt5295::usb::video`] fed from [`crate::camera`]. One video device; the program chooses the
//! lens ([`Camera::start`]), also while streaming.
//!
//! ```ignore
//! camera.start(Lens::Front)?;
//! camera.set_longest_exposure(Some(5));                 // 20 pictures a second instead of 12 indoors; None afterwards
//! let Ok(mut webcam) = Webcam::start(webcam::own_buffer().unwrap()) else { panic!() };
//! loop {
//!     apx::service();
//!     let state = webcam.poll(&mut camera, &mut |luma, chroma, width, height, out| encode_jpeg(...));
//!     if webcam.listening() { webcam.audio(&samples); }        // 32 kHz mono, as often as the microphone has some
//!     if state == WebcamState::Unplugged || back_pressed() { break; }
//! }
//! let work = webcam.stop();                                    // the debug link is back
//! ```
//! - The encoder is the program's, [`crate::jpeg`] or another: a JPEG of an NV21 picture (planes `luma` and V, U `chroma`, rows of
//!   `width`, on 32-byte boundaries) into `out` (on a 32-byte boundary, [`JPEG_BYTES`]), and its length.
//! - [`Camera::poll`] and `poll_video` are [`Webcam::poll`]'s while a webcam runs; [`Camera::poll`] afterwards gives the 320 x 240 picture again.
//! - 64 ms of sound are held. A source that must not wait for the program's loop registers itself with [`jt5295::service::on_poll`].
//! - The computer's controls (brightness, exposure...) are accepted and do nothing.
//! - A computer does not say when it closes the video. [`WebcamState::Streaming`] ends when it has taken nothing for a second, and
//!   comes back when it takes something again.
//!
//! - Beside the card as a disk ([`crate::livedisk::start`]) the computer finds the webcam all the time. [`opened`] and [`watched`] then say when
//!   to start a [`Webcam`]; nothing changes on the bus when it starts and stops.
//!
//! See [`crate::usb`] for the debug link.
use crate::camera::{Camera, HEIGHT, PHOTO_HEIGHT, PHOTO_WIDTH, WIDTH};
use crate::println;
use crate::usb::{self, Link, Watch};
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
use jt5295::usb::video;

/// Audio samples per second.
pub const AUDIO_RATE: u32 = video::AUDIO_RATE;
/// The room for one JPEG.
pub const JPEG_BYTES: usize = 192 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebcamState {
    /// No computer yet.
    Waiting,
    Connected,
    /// A program on the computer takes the video.
    Streaming,
    /// The computer was there and has not been heard for a second (also when it sleeps).
    Unplugged,
}

/// The memory a webcam works in: a JPEG. The second 640 x 480 picture it needs is the camera's ([`Camera::poll_video`]).
pub const WORK_BYTES: usize = JPEG_BYTES;

#[repr(C, align(32))]
struct Work([u8; WORK_BYTES]);
static mut OWN: Work = Work([0; WORK_BYTES]);
static LENT: AtomicBool = AtomicBool::new(false);

/// A buffer of [`WORK_BYTES`], once, for a program that has none to lend (it is linked only if this is called).
pub fn own_buffer() -> Option<&'static mut [u8]> {
    if LENT.load(Relaxed) {
        return None;
    }
    LENT.store(true, Relaxed);
    // SAFETY: handed out once.
    Some(unsafe { &mut (*&raw mut OWN).0 })
}

/// How many times the computer has asked for video since the program began.
pub fn opened() -> u32 {
    video::opened()
}
/// The computer has asked for video, and as far as known still wants it.
pub fn watched() -> bool {
    video::watching()
}

static TAKEN: AtomicBool = AtomicBool::new(false);
/// There is a [`Webcam`].
#[cfg(feature = "livedisk")]
pub(crate) fn running() -> bool {
    TAKEN.load(Relaxed)
}

pub struct Webcam<'a> {
    /// The JPEG's room, on a cache line boundary. Not touched while `video::busy`.
    work: &'a mut [u8],
    watch: Watch,
    failures: u32,
    /// The camera's picture number last sent.
    sent: u32,
    /// The camera is a webcam and a disk whether or not this runs.
    beside: bool,
    before: (u32, u32),
}

impl<'a> Webcam<'a> {
    /// Leaves the debug link for the webcam, unless the camera is one already, beside a disk. `work` is the memory it uses until it stops, at least [`WORK_BYTES`] and on a 32-byte
    /// boundary ([`own_buffer`], or a buffer the program has no use for meanwhile). If it is not, or USB is in another mode, `work`
    /// comes back as the error.
    pub fn start(work: &'a mut [u8]) -> Result<Webcam<'a>, &'a mut [u8]> {
        let beside = jt5295::usb::composite::running();
        if work.len() < WORK_BYTES || work.as_ptr() as usize % 32 != 0 || TAKEN.load(Relaxed) || usb::busy() && !beside {
            return Err(work);
        }
        TAKEN.store(true, Relaxed);
        if !beside {
            video::start();
        }
        Ok(Webcam { work, watch: Watch::new(), failures: 0, sent: 0, beside, before: video::frames() })
    }

    /// The picture size the computer has chosen.
    pub fn size(&self) -> (usize, usize) {
        if video::size().0 as usize == WIDTH { (WIDTH, HEIGHT) } else { (PHOTO_WIDTH, PHOTO_HEIGHT) }
    }
    /// Frames sent whole.
    pub fn frames(&self) -> u32 {
        video::frames().0.wrapping_sub(self.before.0)
    }

    /// Takes the camera's new picture, and sends it if the computer wants one and the last has gone. Call it with
    /// [`crate::service`] in a tight loop. The camera runs whether or not the computer is looking, so that the program can show
    /// [`Camera::latest`] on the screen ([`crate::Display::present_latest`]), after this: the computer's pictures come first.
    pub fn poll(&mut self, camera: &mut Camera, encode: &mut dyn FnMut(&[u8], &[u8], usize, usize, &mut [u8]) -> Option<usize>) -> WebcamState {
        // Every time, so that the capture is re-armed as soon as a picture is complete, also while one is being sent.
        if self.size().0 == WIDTH {
            camera.poll();
        } else {
            camera.poll_video();
        }
        match self.watch.link() {
            Link::Waiting => return WebcamState::Waiting,
            Link::Lost => return WebcamState::Unplugged,
            Link::Up => {}
        }
        if !video::watching() {
            return WebcamState::Connected;
        }
        if !video::busy()
            && let Some(picture) = camera.latest()
            && picture.number != self.sent
            && picture.width == self.size().0
        {
            self.sent = picture.number;
            let height = picture.width * 3 / 4;
            let length = encode(picture.luma, picture.chroma, picture.width, height, &mut self.work[..JPEG_BYTES]);
            // SAFETY: `work` is written only when no frame is on its way, and given back after `video::stop`.
            if !length.and_then(|n| self.work.get(..n)).is_some_and(|jpeg| unsafe { video::send_frame(jpeg) }) {
                if self.failures == 0 {
                    println!("apx: webcam: frame not sent: {length:?} bytes");
                }
                self.failures += 1;
            }
        }
        WebcamState::Streaming
    }

    /// A program on the computer is recording.
    pub fn listening(&self) -> bool {
        video::listening()
    }
    /// Microphone samples, mono at [`AUDIO_RATE`]. Their offset is removed and their level set (automatic gain). When more than
    /// 64 ms are waiting the oldest go.
    pub fn audio(&mut self, samples: &[i16]) {
        video::write_audio(samples);
    }

    /// Back to the debug link, and `work` back.
    pub fn stop(mut self) -> &'a mut [u8] {
        core::mem::take(&mut self.work)
    }
}

impl Drop for Webcam<'_> {
    fn drop(&mut self) {
        let (sent, dropped) = (self.frames(), video::frames().1.wrapping_sub(self.before.1));
        println!("apx: webcam: over, {sent} frames sent, {dropped} given up, {} failed", self.failures);
        if self.beside { video::cancel() } else { video::stop() }
        TAKEN.store(false, Relaxed);
    }
}
