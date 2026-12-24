//! The camera as a USB webcam with microphone: standard video (UVC, motion JPEG, 640 x 480 or 320 x 240) and audio (UAC 1, mono
//! 16-bit, 32 kHz) classes, the SDK's `uvc.c` and `uac.c` fed from [`crate::camera`]. One video device; the program chooses the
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
//! - The encoder is the program's (`apx` has none): a JPEG of an NV21 picture (planes `luma` and V, U `chroma`, rows of `width`,
//!   on 32-byte boundaries) into `out` (on a 32-byte boundary, [`JPEG_BYTES`]), and its length.
//! - [`Camera::poll`] and `poll_video` are [`Webcam::poll`]'s while a webcam runs; [`Camera::poll`] afterwards gives the 320 x 240 picture again.
//! - The microphone ring holds 64 ms. [`Webcam::set_audio_service`] gives a function that every USB poll calls, for a source
//!   that must not wait for the program's loop.
//! - The computer's controls (brightness, exposure...), which the SDK's descriptors offer, are accepted and do nothing.
//! - [`WebcamState::Streaming`] does not end when the computer closes the video: bulk streaming has no stop.
//! - A computer that closes the video in the middle of a frame can leave the SDK's endpoint stuck, and `uvc.c` then sends
//!   nothing for ever (seen on the camera; reproduced by the emulator's computer). [`Webcam::poll`] notices a refused frame, or
//!   a second without one, and resets the endpoint. The first time it logs its state and calls [`Webcam::set_stall_report`]'s
//!   function; afterwards the resets are only counted. A computer that has closed or hidden the video is such a second too.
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
    fn apx_usb_uvc_session(stream: u32) -> u32;
    fn apx_usb_uvc_frames_aborted(stream: u32) -> u32;
    fn usbd_edpt_busy(port: u8, address: u8) -> bool;
    /// TinyUSB: stall then clear, which drops the transfer and releases the endpoint.
    fn usbd_edpt_abort(port: u8, address: u8);
}
/// The video stream's endpoint (uvc.c).
const VIDEO_ENDPOINT: u8 = 0x82;

/// Before the JPEG: uvc.c writes its payload header there (and may pad the JPEG by one byte).
const HEAD: usize = 32;
/// The memory a webcam works in: a JPEG (192 KB). The second 640 x 480 picture it needs is the camera's ([`Camera::poll_video`]).
pub const WORK_BYTES: usize = HEAD + JPEG_BYTES + 32;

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

static TAKEN: AtomicBool = AtomicBool::new(false);

pub struct Webcam<'a> {
    /// The JPEG's room, on a cache line boundary.
    work: &'a mut [u8],
    watch: Watch,
    failures: u32,
    /// The camera's picture number last sent.
    sent: u32,
    /// Frames gone, and since when there has been no other (or since the endpoint was last reset).
    gone: (u32, Instant),
    resets: u32,
    report: Option<fn()>,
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
        Ok(Webcam { work, watch: Watch::new(), failures: 0, sent: 0, gone: (0, Instant::now()), resets: 0, report: None })
    }

    /// The picture size the computer has chosen.
    pub fn size(&self) -> (usize, usize) {
        if unsafe { apx_usb_uvc_frame_index(0) } == 2 { (WIDTH, HEIGHT) } else { (PHOTO_WIDTH, PHOTO_HEIGHT) }
    }
    /// Frames sent whole.
    pub fn frames(&self) -> u32 {
        unsafe { apx_usb_uvc_frames_sent(0) }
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
        if !unsafe { apx_usb_uvc_streaming(0) } {
            self.gone.1 = Instant::now();
            return WebcamState::Connected;
        }
        if self.frames() != self.gone.0 {
            self.gone = (self.frames(), Instant::now());
        }
        let mut refused = false;
        if !unsafe { apx_usb_uvc_busy(0) }
            && let Some(picture) = camera.latest()
            && picture.number != self.sent
            && picture.width == self.size().0
        {
            self.sent = picture.number;
            // uvc.c is done with the buffer (not busy)
            let jpeg = &mut self.work[HEAD..HEAD + JPEG_BYTES];
            let t = Instant::now();
            let height = picture.width * 3 / 4;
            let length = encode(picture.luma, picture.chroma, picture.width, height, jpeg);
            if let Some(n) = length.filter(|&n| n <= JPEG_BYTES)
                && unsafe { apx_usb_uvc_send_frame(0, jpeg.as_ptr(), n) } != 0
            {
                if self.failures == 0 {
                    println!("apx: webcam: frame of {n} bytes not sent after {} ms", t.ms_since());
                }
                self.failures += 1;
                refused = true;
            }
        }
        let still = self.gone.1.ms_since();
        if still >= 1000 || (refused && still >= 200) {
            self.unstick();
        }
        WebcamState::Streaming
    }

    /// No frame goes: says how things stand, then resets the video endpoint. Busy, `uvc.c` then gives its frame up; not busy,
    /// the endpoint's claim is released.
    fn unstick(&mut self) {
        // only the first in full: a computer that is not looking gives one a second, and the log is a small ring
        self.resets += 1;
        if self.resets == 1 {
            // SAFETY: plain reads of uvc.c's and TinyUSB's state.
            unsafe {
                println!(
                    "apx: webcam: no frame for {} ms: {} sent, {} aborted, {} refused, session {}, busy {}, endpoint busy {}; resetting it",
                    self.gone.1.ms_since(),
                    self.frames(),
                    apx_usb_uvc_frames_aborted(0),
                    self.failures,
                    apx_usb_uvc_session(0),
                    apx_usb_uvc_busy(0),
                    usbd_edpt_busy(0, VIDEO_ENDPOINT)
                );
            }
            if let Some(report) = self.report {
                report();
            }
        }
        // SAFETY: between USB polls, and the stream's own endpoint.
        unsafe { usbd_edpt_abort(0, VIDEO_ENDPOINT) };
        self.gone.1 = Instant::now();
    }
    /// A function to call when the state of a stuck stream is logged, before the reset (the SDK's `apx_uvc_diag`, say).
    pub fn set_stall_report(&mut self, report: fn()) {
        self.report = Some(report);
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
        println!("apx: webcam: over, {} frames sent, {} endpoint resets", self.frames(), self.resets);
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
