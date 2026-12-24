//! The camera as a USB webcam with microphone: standard video (UVC, motion JPEG, 640 x 480 or 320 x 240) and audio (UAC 1, mono
//! 16-bit, 32 kHz) classes, the SDK's `uvc.c` and `uac.c` fed from [`crate::camera`]. One video device; the program chooses the
//! lens ([`Camera::start`]), also while streaming.
//!
//! ```ignore
//! camera.start(Lens::Front)?;
//! let Ok(mut webcam) = Webcam::start(webcam::own_buffer().unwrap()) else { panic!() };
//! loop {
//!     apx::service();
//!     let state = webcam.poll(&mut camera, &mut |luma, chroma, width, height, out| encode_jpeg(...));
//!     if webcam.listening() { webcam.audio(&samples); }        // 32 kHz mono, as often as the microphone has some
//!     if state == WebcamState::Unplugged || back_pressed() { break; }
//! }
//! let work = webcam.stop();                                    // the debug link is back
//! ```
//! - The encoder is the program's (`apx` has none): a JPEG of an NV21 picture (planes `luma` and V, U `chroma`, rows of `width`,
//!   on 32-byte boundaries) into `out` (on a 32-byte boundary, [`JPEG_BYTES`]), and its length.
//! - [`Camera::poll`] must not be called while a webcam runs; [`Camera::poll`] afterwards gives the 320 x 240 picture again.
//! - The microphone ring holds 64 ms. [`Webcam::set_audio_service`] gives a function that every USB poll calls, for a source
//!   that must not wait for the program's loop.
//! - The computer's controls (brightness, exposure...), which the SDK's descriptors offer, are accepted and do nothing.
//! - [`WebcamState::Streaming`] does not end when the computer closes the video: bulk streaming has no stop.
//!
//! See [`crate::usb`] for the debug link. The program's Makefile needs `-DAPX_USB_MSC=1 -DAPX_USB_UVC=1 -DAPX_USB_UAC=1` and
//! `uvc.c`, `uac.c`, `msc_device.c`, `video_device.c` (see `../devices/Makefile`); never `camera.c`.
use crate::camera::{Camera, HEIGHT, PHOTO_HEIGHT, PHOTO_WIDTH, WIDTH};
use crate::println;
use crate::time::Instant;
use crate::usb::{self, Link, Watch};
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Audio samples per second.
pub const AUDIO_RATE: u32 = 32_000;
/// The room for one JPEG.
pub const JPEG_BYTES: usize = 192 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebcamState {
    /// No computer yet.
    Waiting,
    Connected,
    /// A program on the computer has asked for video.
    Streaming,
    /// The computer was there and has not been heard for a second (also when it sleeps).
    Unplugged,
}

unsafe extern "C" {
    fn apx_usb_uvc_streaming(stream: u32) -> bool;
    fn apx_usb_uvc_busy(stream: u32) -> bool;
    fn apx_usb_uvc_send_frame(stream: u32, jpeg: *const u8, bytes: usize) -> i32;
    fn apx_usb_uvc_frame_index(stream: u32) -> u32;
    fn apx_usb_uvc_frames_sent(stream: u32) -> u32;
    fn apx_usb_uac_streaming() -> bool;
    fn apx_usb_uac_write(samples: *const i16, count: u32) -> u32;
    fn apx_usb_uac_set_service(service: Option<extern "C" fn()>);
}

const SECOND_BYTES: usize = PHOTO_WIDTH * PHOTO_HEIGHT * 3 / 2;
/// Before the JPEG: uvc.c writes its payload header there (and may pad the JPEG by one byte).
const HEAD: usize = 32;
/// The memory a webcam works in: a JPEG and a second 640 x 480 picture (653 KB).
pub const WORK_BYTES: usize = SECOND_BYTES + HEAD + JPEG_BYTES + 32;

#[repr(C, align(32))]
struct Work([u8; WORK_BYTES]);
#[unsafe(link_section = ".jpeg_buffer.apx_webcam")]
static mut OWN: Work = Work([0; WORK_BYTES]);
static LENT: AtomicBool = AtomicBool::new(false);

/// A buffer of [`WORK_BYTES`] in `.jpeg_buffer`, once, for a program that has none to lend (it is linked only if this is called).
pub fn own_buffer() -> Option<&'static mut [u8]> {
    if LENT.load(Relaxed) {
        return None;
    }
    LENT.store(true, Relaxed);
    // SAFETY: handed out once.
    Some(unsafe { &mut (*&raw mut OWN).0 })
}

static TAKEN: AtomicBool = AtomicBool::new(false);

pub struct Webcam<'a> {
    /// [`SECOND_BYTES`], then the JPEG's room; on a cache line boundary.
    work: &'a mut [u8],
    watch: Watch,
    failures: u32,
}

impl<'a> Webcam<'a> {
    /// Leaves the debug link for the webcam. `work` is the memory it uses until it stops, at least [`WORK_BYTES`] and on a 32-byte
    /// boundary ([`own_buffer`], or a buffer the program has no use for meanwhile). If it is not, or USB is in another mode, `work`
    /// comes back as the error.
    pub fn start(work: &'a mut [u8]) -> Result<Webcam<'a>, &'a mut [u8]> {
        if work.len() < WORK_BYTES || work.as_ptr() as usize % 32 != 0 {
            return Err(work);
        }
        if TAKEN.load(Relaxed) || usb::busy() || !usb::set_mode(usb::MODE_WEBCAM) {
            return Err(work);
        }
        TAKEN.store(true, Relaxed);
        Ok(Webcam { work, watch: Watch::new(), failures: 0 })
    }

    /// The picture size the computer has chosen.
    pub fn size(&self) -> (usize, usize) {
        if unsafe { apx_usb_uvc_frame_index(0) } == 2 { (WIDTH, HEIGHT) } else { (PHOTO_WIDTH, PHOTO_HEIGHT) }
    }
    /// Frames sent whole.
    pub fn frames(&self) -> u32 {
        unsafe { apx_usb_uvc_frames_sent(0) }
    }

    /// Sends a new picture if the computer wants one and the last has gone. Call it with [`crate::service`] in a tight loop.
    pub fn poll(&mut self, camera: &mut Camera, encode: &mut dyn FnMut(&[u8], &[u8], usize, usize, &mut [u8]) -> Option<usize>) -> WebcamState {
        match self.watch.link() {
            Link::Waiting => return WebcamState::Waiting,
            Link::Lost => return WebcamState::Unplugged,
            Link::Up => {}
        }
        if !unsafe { apx_usb_uvc_streaming(0) } {
            return WebcamState::Connected;
        }
        if !unsafe { apx_usb_uvc_busy(0) } {
            let width = self.size().0;
            let (second, rest) = self.work.split_at_mut(SECOND_BYTES);
            // uvc.c is done with the buffer (not busy)
            let jpeg = &mut rest[HEAD..HEAD + JPEG_BYTES];
            let t = Instant::now();
            let length = if width == WIDTH {
                camera.poll().and_then(|p| encode(p.luma(), p.chroma(), WIDTH, HEIGHT, jpeg))
            } else {
                camera.poll_full(second.as_mut_ptr()).and_then(|(l, c)| encode(l, c, PHOTO_WIDTH, PHOTO_HEIGHT, jpeg))
            };
            if let Some(n) = length.filter(|&n| n <= JPEG_BYTES)
                && unsafe { apx_usb_uvc_send_frame(0, jpeg.as_ptr(), n) } != 0
            {
                if self.failures == 0 {
                    println!("apx: webcam: frame of {n} bytes not sent after {} ms", t.ms_since());
                }
                self.failures += 1;
            }
        }
        WebcamState::Streaming
    }

    /// A program on the computer is recording.
    pub fn listening(&self) -> bool {
        unsafe { apx_usb_uac_streaming() }
    }
    /// Microphone samples, mono at [`AUDIO_RATE`]. `uac.c` removes their offset and sets their level (automatic gain). When its
    /// ring is full the oldest go.
    pub fn audio(&mut self, samples: &[i16]) {
        unsafe { apx_usb_uac_write(samples.as_ptr(), samples.len() as u32) };
    }
    /// A function every USB poll calls, `None` to remove it (done by [`Webcam::stop`]).
    pub fn set_audio_service(&mut self, service: Option<extern "C" fn()>) {
        unsafe { apx_usb_uac_set_service(service) };
    }

    /// Back to the debug link, and `work` back.
    pub fn stop(mut self) -> &'a mut [u8] {
        core::mem::take(&mut self.work)
    }
}

impl Drop for Webcam<'_> {
    fn drop(&mut self) {
        println!("apx: webcam: over, {} frames sent", self.frames());
        self.set_audio_service(None);
        usb::set_mode(usb::MODE_DEBUG);
        TAKEN.store(false, Relaxed);
    }
}

// uvc.c keeps the computer's picture controls in the SDK's camera.c, which pulses a motor line of this board and is never
// linked. These stand in: the values are kept and applied to nothing. `struct apx_camera_controls` is 16 bytes.
#[repr(C, align(4))]
#[derive(Clone, Copy)]
struct Controls([u8; 16]);
/// auto exposure, auto white balance, dynamic frame rate, gain 240, contrast 136, brightness 64, as the SDK's defaults.
static mut CONTROLS: Controls = Controls([1, 1, 1, 240, 136, 64, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);

#[unsafe(no_mangle)]
unsafe extern "C" fn apx_camera_controls_get(_camera: u32, out: *mut u8) {
    unsafe { out.cast::<Controls>().write(*&raw const CONTROLS) };
}
#[unsafe(no_mangle)]
unsafe extern "C" fn apx_camera_controls_set(_camera: u32, new: *const u8) -> i32 {
    unsafe { *&raw mut CONTROLS = new.cast::<Controls>().read() };
    0
}
