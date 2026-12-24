//! The two image sensors: a live 320 x 240 picture, and 640 x 480 photos.
//!
//! The register sequences ([`crate::sensor`], [`crate::capture`]) are copied from this camera's own firmware; this module calls them in
//! the order photo-print and Pocket Dimensional 1000 do (photo-print: the C program this was taken from, `re/printer/photo-print.md`). The SDK's own camera driver is for another
//! board and must not be linked: it pulses PD0, a motor line of the printer here.
//!
//! ```ignore
//! let mut camera = Camera::take().unwrap();
//! camera.start(Lens::Front)?;
//! loop {
//!     apx::service();
//!     if let Some(picture) = camera.poll() {
//!         board.display.present_live(&picture);
//!     }                                              // the picture's buffer goes back to the capture here
//! }
//! ```
//! Pictures are NV21: a plane of brightness (luma), then a plane of V, U pairs, one for each 2 x 2 pixels.
use crate::println;
use crate::sensor::{self, ACK, IdRead, Phase, SKIPPED, TIMEOUT};
use crate::{capture, sys};
use crate::time::{Instant, TICK_HZ};
use core::sync::atomic::{AtomicBool, Ordering};
use embedded_graphics::{Pixel, draw_target::DrawTarget, geometry::{OriginDimensions, Size}, pixelcolor::{Gray8, GrayColor}};

pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 240;
pub const PHOTO_WIDTH: usize = 640;
pub const PHOTO_HEIGHT: usize = 480;
const FRAME_TIMEOUT_TICKS: u32 = TICK_HZ;
const PHOTO_TIMEOUT_TICKS: u32 = 3 * TICK_HZ / 2;
const RESTARTS: u32 = 2;
/// Four times.
pub const ZOOM_MAX: u32 = 40;
/// Up to here the capture's scaler takes a smaller part of the sensor's picture; beyond (the scaler cannot enlarge) the live picture
/// is enlarged by computation from that part.
const SCALER_ZOOM_MAX: u32 = 20;

#[repr(C, align(32))]
struct LiveBuf {
    luma: [u8; WIDTH * HEIGHT],
    chroma: [u8; WIDTH * HEIGHT / 2],
}
#[repr(C, align(32))]
struct PhotoBuf {
    luma: [u8; PHOTO_WIDTH * PHOTO_HEIGHT],
    chroma: [u8; PHOTO_WIDTH * PHOTO_HEIGHT / 2],
}
const LIVE_BYTES: usize = size_of::<LiveBuf>();
const PHOTO_BYTES: usize = size_of::<PhotoBuf>();
const _: () = assert!(LIVE_BYTES == WIDTH * HEIGHT * 3 / 2 && PHOTO_BYTES == PHOTO_WIDTH * PHOTO_HEIGHT * 3 / 2);

// NOLOAD sections: never stored in the image.
#[unsafe(link_section = ".screen_buffer.apx_live")]
static mut LIVE: [LiveBuf; 2] = [const { LiveBuf { luma: [0; WIDTH * HEIGHT], chroma: [0; WIDTH * HEIGHT / 2] } }; 2];
#[unsafe(link_section = ".large_buffer")]
static mut PHOTO: PhotoBuf = PhotoBuf { luma: [0; PHOTO_WIDTH * PHOTO_HEIGHT], chroma: [0; PHOTO_WIDTH * PHOTO_HEIGHT / 2] };

fn live(n: usize) -> *mut LiveBuf {
    unsafe { (&raw mut LIVE).cast::<LiveBuf>().add(n) }
}

static TAKEN: AtomicBool = AtomicBool::new(false);
static CAPTURING: AtomicBool = AtomicBool::new(false);

/// Whether the capture block is writing pictures into memory. The printer refuses to start while it is.
pub fn capturing() -> bool {
    CAPTURING.load(Ordering::Relaxed)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lens {
    /// The lens on the front of the camera.
    Front,
    /// The one on the screen's side; its picture is mirrored, as selfie cameras' are.
    Selfie,
}

impl Lens {
    pub const fn other(self) -> Lens {
        match self {
            Lens::Front => Lens::Selfie,
            Lens::Selfie => Lens::Front,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraError {
    /// The print head's supply reads on: nothing on the shared pins was touched. Turn the camera off.
    HeadSupplyOn,
    /// No sensor this crate can drive answered.
    NoSensor,
    /// The sensor stopped acknowledging at this pair of its register table.
    Setup { pair: u32 },
    /// No picture came in time.
    NoPicture,
    /// [`Camera::start`] first.
    NotStarted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Off,
    /// Live pictures come out of [`Camera::poll`].
    Live,
    /// The sensor runs but the capture is stopped, after [`Camera::take_photo`] or [`Camera::pause`]; [`Camera::resume`] goes on.
    Paused,
    /// Starting failed, or pictures stopped coming and two automatic restarts did not help.
    Failed(CameraError),
}

/// The image sensors. One at a time runs.
pub struct Camera {
    state: State,
    lens: Lens,
    /// The live buffer being filled, if any.
    armed: Option<usize>,
    armed_since: Instant,
    /// The digital zoom in tenths, 10 (none) to [`ZOOM_MAX`].
    zoom: u32,
    /// The zoom whose window the capture was last given.
    window_zoom: u32,
    /// The photo buffer holds the last photo taken.
    kept: bool,
    pictures: u32,
    errors: u32,
    restarts: u32,
    /// The capture is filling full-size pictures, for [`Camera::poll_full`].
    #[cfg(feature = "webcam")]
    full: bool,
}

/// Gives a buffer to the capture's DMA: nothing of it stays in the data cache.
fn hand_over<T>(buffer: *mut T) {
    unsafe {
        sys::apx_dma_clean(buffer as *const _, size_of::<T>());
        sys::apx_dma_invalidate(buffer.cast(), size_of::<T>());
    }
}
fn take_back<T>(buffer: *mut T) {
    unsafe { sys::apx_dma_invalidate(buffer.cast(), size_of::<T>()) };
}

impl Camera {
    /// The one `Camera`; `None` while another exists. Touches no register.
    pub fn take() -> Option<Camera> {
        if TAKEN.load(Ordering::Relaxed) {
            return None;
        }
        TAKEN.store(true, Ordering::Relaxed);
        Some(Camera { state: State::Off, lens: Lens::Front, armed: None, armed_since: Instant::now(), zoom: 10, window_zoom: 10, kept: false, pictures: 0, errors: 0, restarts: 0, #[cfg(feature = "webcam")] full: false })
    }
    pub fn state(&self) -> State {
        self.state
    }
    pub fn lens(&self) -> Lens {
        self.lens
    }
    /// Live pictures since the last start or resume.
    pub fn pictures(&self) -> u32 {
        self.pictures
    }
    /// Error events of the capture block since the `Camera` was taken.
    pub fn errors(&self) -> u32 {
        self.errors
    }

    /// Starts one lens (the other goes to sleep) and the live picture. Takes about a second.
    pub fn start(&mut self, lens: Lens) -> Result<(), CameraError> {
        self.restarts = 0;
        self.start_sensor(lens)
    }

    fn start_sensor(&mut self, lens: Lens) -> Result<(), CameraError> {
        self.lens = lens;
        let r = self.bring_up(lens as u32);
        match r {
            Ok(()) => self.state = State::Live,
            Err(e) => {
                println!("apx: camera {lens:?}: {e:?}");
                if e != CameraError::HeadSupplyOn {
                    self.capture_off();
                }
                self.state = State::Failed(e);
            }
        }
        r
    }

    /// photo-print's `sensor_start`: the stock sensor switch 0x02049570.
    fn bring_up(&mut self, index: u32) -> Result<(), CameraError> {
        if sensor::printer_supply_high() {
            return Err(CameraError::HeadSupplyOn);
        }
        self.capture_off();
        let mut first_stop = Phase { result: SKIPPED, status: 0 };
        sensor::select(index);
        sensor::bus_setup(&mut first_stop);
        let mut id = 0;
        for profile in &sensor::PROFILES {
            let mut r = IdRead::new();
            sensor::id_read(profile, &mut r);
            let answered = r.address_w.result == ACK && r.address_r.result == ACK;
            let read = r.data.result != TIMEOUT && r.data.result != SKIPPED;
            if answered && read && r.value == profile.id {
                id = profile.id;
                break;
            }
        }
        if id != 0x39 {
            return Err(CameraError::NoSensor);
        }
        let (pair, result) = sensor::program_id39();
        if result != ACK {
            return Err(CameraError::Setup { pair });
        }
        sensor::mclk_id39();
        sensor::dvp_pins();
        capture::dvp_setup_id39();
        self.arm_first();
        let orientation = sensor::orientation_id39(index);
        unsafe { sys::apx_delay_ms(400) };
        capture::enable();
        capture::disable();
        let effect = sensor::effect_none_id39();
        if orientation != ACK || effect != ACK {
            println!("apx: camera: a write after the register table was not acknowledged; going on");
        }
        self.capture_on();
        Ok(())
    }

    /// The scaler at 320 x 240, filling live buffer 0.
    fn arm_first(&mut self) {
        hand_over(live(0));
        hand_over(live(1));
        self.window_zoom = self.zoom.min(SCALER_ZOOM_MAX);
        let ((x, w), (y, h)) = window(self.window_zoom);
        let (x, y) = ((x as u32, (x + w) as u32), (y as u32, (y + h) as u32));
        unsafe { capture::scaled_window(x, y, &raw mut (*live(0)).luma as *mut u8, &raw mut (*live(0)).chroma as *mut u8, WIDTH as u32, HEIGHT as u32, WIDTH as u32) };
    }

    pub fn zoom(&self) -> u32 {
        self.zoom
    }
    /// The middle of the sensor's picture, enlarged `tenths` / 10 times, 10 to [`ZOOM_MAX`]: in the live picture by the capture's
    /// scaler, in [`take_photo`](Self::take_photo)'s by computation.
    pub fn set_zoom(&mut self, tenths: u32) {
        let tenths = tenths.clamp(10, ZOOM_MAX);
        if tenths == self.zoom {
            return;
        }
        // the capture takes it at the end of its current picture, in `poll`
        self.zoom = tenths;
    }
    fn capture_on(&mut self) {
        CAPTURING.store(true, Ordering::Relaxed);
        capture::enable();
        self.armed = Some(0);
        self.armed_since = Instant::now();
        self.pictures = 0;
    }
    /// Stock 0x0202feb0(0): nothing writes into memory from here on.
    fn capture_off(&mut self) {
        capture::gate_on();
        capture::disable();
        capture::scaled_off();
        self.armed = None;
        CAPTURING.store(false, Ordering::Relaxed);
        #[cfg(feature = "webcam")]
        {
            self.full = false;
        }
    }

    /// Stops the pictures; the sensor stays set up. The printer needs this (or [`take_photo`](Self::take_photo)) first.
    pub fn pause(&mut self) {
        if self.state == State::Live {
            self.capture_off();
            self.state = State::Paused;
        }
    }
    /// The live picture again, after a photo, a pause or a print.
    pub fn resume(&mut self) -> Result<(), CameraError> {
        match self.state {
            State::Live => return Ok(()),
            State::Paused => {}
            State::Off => return Err(CameraError::NotStarted),
            State::Failed(e) => return Err(e),
        }
        if sensor::printer_supply_high() {
            return Err(CameraError::HeadSupplyOn);
        }
        self.capture_off();
        self.arm_first();
        self.capture_on();
        self.restarts = 0;
        self.state = State::Live;
        Ok(())
    }

    /// A new live picture, if one has come since the last call. If none comes for a second the sensor is started again, twice at most
    /// (that takes about a second each time); then the state becomes [`State::Failed`].
    pub fn poll(&mut self) -> Option<LiveFrame<'_>> {
        if self.state != State::Live {
            return None;
        }
        #[cfg(feature = "webcam")]
        if self.full {
            self.capture_off();
            self.arm_first();
            self.capture_on();
        }
        if let Some(done) = self.armed {
            let status = self.status();
            if status & capture::STATUS_SCALED_DONE != 0 && !capture::armed() {
                capture::ack(status & !capture::STATUS_ERRORS);
                // A new zoom: between two pictures, as stock, and only once the capture has taken the last one.
                let want = self.zoom.min(SCALER_ZOOM_MAX);
                if want != self.window_zoom && capture::latched() {
                    let ((x, w), (y, h)) = window(want);
                    capture::set_window((x as u32, (x + w) as u32), (y as u32, (y + h) as u32), WIDTH as u32, HEIGHT as u32);
                    self.window_zoom = want;
                }
                // The other buffer is free: a LiveFrame borrows the Camera, so none is out while this runs.
                self.arm(done ^ 1);
                take_back(live(done));
                self.pictures += 1;
                if self.zoom > SCALER_ZOOM_MAX {
                    // SAFETY: the capture is filling the other buffer.
                    let picture = unsafe { &mut *live(done) };
                    let w = (WIDTH * SCALER_ZOOM_MAX as usize / self.zoom as usize) & !3;
                    let h = (HEIGHT * SCALER_ZOOM_MAX as usize / self.zoom as usize) & !3;
                    let (x, y) = ((WIDTH - w) / 2 & !1, (HEIGHT - h) / 2 & !1);
                    enlarge_live::<1>(&mut picture.luma, WIDTH, HEIGHT, x, y, w, h);
                    enlarge_live::<2>(&mut picture.chroma, WIDTH / 2, HEIGHT / 2, x / 2, y / 2, w / 2, h / 2);
                }
                return Some(LiveFrame { n: done, camera: self });
            }
        }
        self.watch();
        None
    }

    /// Restarts the sensor if no picture has come for too long.
    fn watch(&mut self) {
        if self.armed_since.ticks_since() >= FRAME_TIMEOUT_TICKS {
            if self.restarts < RESTARTS {
                self.restarts += 1;
                println!("apx: camera: no picture for 1 s after {}: restart {} of {}", self.pictures, self.restarts, RESTARTS);
                if !sensor::printer_supply_high() {
                    sensor::reg_write(0x42, 0xfd, 0x00); // photo-print: the sensor's register page 0 first
                }
                let _ = self.start_sensor(self.lens);
            } else {
                println!("apx: camera: no picture, restarts used");
                self.capture_off();
                self.state = State::Failed(CameraError::NoPicture);
            }
        }
    }

    /// A new live picture at 640 x 480 (brightness, then V, U), if one has come since the last call: [`poll`](Self::poll) at full
    /// size, for [`crate::webcam`]. The pictures go in turn to the photo buffer and to `second`, which must be as big
    /// (460,800 bytes), on a cache line boundary and nobody else's while the capture runs.
    #[cfg(feature = "webcam")]
    pub(crate) fn poll_full(&mut self, second: *mut u8) -> Option<(&[u8], &[u8])> {
        self.kept = false;
        const LUMA: usize = PHOTO_WIDTH * PHOTO_HEIGHT;
        let buffer = |n: usize| if n == 0 { (&raw mut PHOTO).cast::<u8>() } else { second };
        if self.state != State::Live {
            return None;
        }
        if !self.full {
            crate::display::wait_idle();
            self.capture_off();
            let b = buffer(0);
            hand_over(b.cast::<PhotoBuf>());
            unsafe { capture::scaled_start(b, b.add(LUMA), PHOTO_WIDTH as u32, PHOTO_HEIGHT as u32, PHOTO_WIDTH as u32) };
            self.capture_on();
            self.full = true;
        }
        if let Some(done) = self.armed {
            let status = self.status();
            if status & capture::STATUS_SCALED_DONE != 0 && !capture::armed() {
                capture::ack(status & !capture::STATUS_ERRORS);
                let next = buffer(done ^ 1);
                hand_over(next.cast::<PhotoBuf>());
                unsafe { capture::rearm(next, next.add(LUMA)) };
                (self.armed, self.armed_since) = (Some(done ^ 1), Instant::now());
                take_back(buffer(done).cast::<PhotoBuf>());
                self.pictures += 1;
                // SAFETY: the capture fills the other buffer, and cannot be re-armed while these borrow the Camera.
                return Some(unsafe {
                    (core::slice::from_raw_parts(buffer(done), LUMA), core::slice::from_raw_parts(buffer(done).add(LUMA), LUMA / 2))
                });
            }
        }
        self.watch();
        None
    }

    fn arm(&mut self, n: usize) {
        unsafe { capture::rearm(&raw mut (*live(n)).luma as *mut u8, &raw mut (*live(n)).chroma as *mut u8) };
        self.armed = Some(n);
        self.armed_since = Instant::now();
    }

    /// The capture's status, its error events counted and recovered from as the stock interrupt handler does.
    fn status(&mut self) -> u32 {
        let status = capture::status();
        if status & capture::STATUS_ERRORS != 0 {
            self.errors += 1;
            capture::recover(status);
            capture::ack(status & capture::STATUS_ERRORS);
        }
        status
    }

    /// Takes a 640 x 480 photo and leaves the capture stopped: [`resume`](Self::resume) for the live picture. As photo-print does, the
    /// second full-size picture is the one kept.
    pub fn take_photo(&mut self) -> Result<Photo<'_>, CameraError> {
        match self.state {
            State::Live | State::Paused => {}
            State::Off => return Err(CameraError::NotStarted),
            State::Failed(e) => return Err(e),
        }
        if sensor::printer_supply_high() {
            return Err(CameraError::HeadSupplyOn);
        }
        crate::display::wait_idle();
        self.capture_off();
        self.kept = false;
        let photo = &raw mut PHOTO;
        let (luma, chroma) = unsafe { (&raw mut (*photo).luma as *mut u8, &raw mut (*photo).chroma as *mut u8) };
        hand_over(photo);
        unsafe { capture::scaled_start(luma, chroma, PHOTO_WIDTH as u32, PHOTO_HEIGHT as u32, PHOTO_WIDTH as u32) };
        CAPTURING.store(true, Ordering::Relaxed);
        capture::enable();
        let mut ok = self.wait_photo();
        if ok {
            unsafe { capture::rearm(luma, chroma) };
            ok = self.wait_photo();
        }
        self.capture_off();
        take_back(photo);
        self.state = State::Paused;
        if ok && self.zoom > 10 {
            // SAFETY: the capture is stopped and the photo is ours.
            let photo = unsafe { &mut *photo };
            let ((x, w), (y, h)) = window(self.zoom);
            enlarge::<1>(&mut photo.luma, PHOTO_WIDTH, PHOTO_HEIGHT, x, y, w, h);
            enlarge::<2>(&mut photo.chroma, PHOTO_WIDTH / 2, PHOTO_HEIGHT / 2, x / 2, y / 2, w / 2, h / 2);
        }
        self.kept = ok;
        if ok { Ok(Photo { camera: self }) } else { Err(CameraError::NoPicture) }
    }
    /// The last photo taken, again: it stays through live pictures, until the next photo or a webcam.
    pub fn last_photo(&mut self) -> Option<Photo<'_>> {
        if !self.kept {
            return None;
        }
        Some(Photo { camera: self })
    }
    fn wait_photo(&mut self) -> bool {
        let from = Instant::now();
        while from.ticks_since() < PHOTO_TIMEOUT_TICKS {
            crate::service();
            let status = self.status();
            if status & capture::STATUS_SCALED_DONE != 0 && !capture::armed() {
                capture::ack(status & !capture::STATUS_ERRORS);
                return true;
            }
        }
        false
    }
}

/// (first column, columns), (first line, lines) of the sensor's picture at a zoom.
fn window(zoom: u32) -> ((usize, usize), (usize, usize)) {
    let w = (PHOTO_WIDTH * 10 / zoom as usize) & !3;
    let h = (PHOTO_HEIGHT * 10 / zoom as usize) & !3;
    (((PHOTO_WIDTH - w) / 2 & !1, w), ((PHOTO_HEIGHT - h) / 2 & !1, h))
}

/// The `w` x `h` part at (x, y) of a `width` x `height` plane of `N`-byte pixels, enlarged to the whole plane, in place: the part is
/// moved to the start, then read back to front with the two source rows of the line kept aside. Bilinear in quarters of a pixel,
/// which needs no multiplication for a pixel (a live picture has to be done between two frames).
fn enlarge<const N: usize>(plane: &mut [u8], width: usize, height: usize, x: usize, y: usize, w: usize, h: usize) {
    let stride = width * N;
    for row in 0..h {
        let from = (y + row) * stride + x * N;
        plane.copy_within(from..from + w * N, row * stride);
    }
    // for each column of the result: the source column on the left, in the high bits, and the quarters towards the next
    let mut columns = [0u16; PHOTO_WIDTH];
    for (i, c) in columns[..width].iter_mut().enumerate() {
        *c = (i * w * 4 / width).min((w - 1) * 4) as u16;
    }
    /// `a` to `b` in `quarters`.
    #[inline(always)]
    fn mix(a: u8, b: u8, quarters: u16) -> u8 {
        let (a, b) = (a as u32, b as u32);
        match quarters {
            0 => a as u8,
            1 => ((a + a + a + b + 2) >> 2) as u8,
            2 => ((a + b + 1) >> 1) as u8,
            _ => ((a + b + b + b + 2) >> 2) as u8,
        }
    }
    let mut rows = [[0u8; PHOTO_WIDTH]; 2];
    let mut held = [usize::MAX; 2];
    let mut between = [0u8; PHOTO_WIDTH];
    for out in (0..height).rev() {
        let at = (out * h * 4 / height).min((h - 1) * 4);
        let (top, fy) = (at / 4, (at % 4) as u16);
        for line in [top, (top + 1).min(h - 1)] {
            if held[line & 1] != line {
                rows[line & 1][..w * N].copy_from_slice(&plane[line * stride..line * stride + w * N]);
                held[line & 1] = line;
            }
        }
        let (a, b) = (&rows[top & 1][..w * N], &rows[(top + 1).min(h - 1) & 1][..w * N]);
        for ((v, &a), &b) in between.iter_mut().zip(a).zip(b) {
            *v = mix(a, b, fy);
        }
        let line = &mut plane[out * stride..(out + 1) * stride];
        for (pixel, &c) in line.chunks_exact_mut(N).zip(&columns) {
            let (left, fx) = ((c / 4) as usize, c % 4);
            let right = (left + 1).min(w - 1);
            for (i, v) in pixel.iter_mut().enumerate() {
                *v = mix(between[left * N + i], between[right * N + i], fx);
            }
        }
    }
}

/// [`enlarge`] for a live picture, which has to be done in a few milliseconds: each pixel the nearest one, no mixing.
fn enlarge_live<const N: usize>(plane: &mut [u8], width: usize, height: usize, x: usize, y: usize, w: usize, h: usize) {
    let stride = width * N;
    for row in 0..h {
        let from = (y + row) * stride + x * N;
        plane.copy_within(from..from + w * N, row * stride);
    }
    let mut columns = [0u16; WIDTH];
    for (i, c) in columns[..width].iter_mut().enumerate() {
        *c = (i * w / width) as u16;
    }
    let mut kept = [0u8; WIDTH];
    let mut held = usize::MAX;
    for out in (0..height).rev() {
        let from = out * h / height;
        if from == held {
            // the same source row as the line below
            plane.copy_within((out + 1) * stride..(out + 2) * stride, out * stride);
            continue;
        }
        held = from;
        kept[..w * N].copy_from_slice(&plane[from * stride..from * stride + w * N]);
        let source = kept.as_chunks::<N>().0;
        for (pixel, &c) in plane[out * stride..(out + 1) * stride].as_chunks_mut::<N>().0.iter_mut().zip(&columns) {
            *pixel = source[c as usize];
        }
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        if capturing() {
            self.capture_off();
        }
        TAKEN.store(false, Ordering::Relaxed);
    }
}

/// A live picture, 320 x 240. Its buffer goes back to the capture when it is dropped. It is also a drawing target (brightness only),
/// so a program can write on it before showing it.
pub struct LiveFrame<'a> {
    n: usize,
    camera: &'a mut Camera,
}

impl LiveFrame<'_> {
    fn buf(&self) -> &LiveBuf {
        // SAFETY: the capture fills the other buffer while this frame exists.
        unsafe { &*live(self.n) }
    }
    pub fn lens(&self) -> Lens {
        self.camera.lens
    }
    pub fn luma(&self) -> &[u8; WIDTH * HEIGHT] {
        &self.buf().luma
    }
    pub fn luma_mut(&mut self) -> &mut [u8; WIDTH * HEIGHT] {
        // SAFETY: as above, and this is the only LiveFrame.
        unsafe { &mut (*live(self.n)).luma }
    }
    pub fn chroma(&self) -> &[u8; WIDTH * HEIGHT / 2] {
        &self.buf().chroma
    }
    /// Both planes, to draw on the picture in colour before showing it.
    pub fn planes_mut(&mut self) -> (&mut [u8; WIDTH * HEIGHT], &mut [u8; WIDTH * HEIGHT / 2]) {
        // SAFETY: as above.
        let b = unsafe { &mut *live(self.n) };
        (&mut b.luma, &mut b.chroma)
    }
}

impl Drop for LiveFrame<'_> {
    fn drop(&mut self) {
        hand_over(live(self.n));
    }
}

impl OriginDimensions for LiveFrame<'_> {
    fn size(&self) -> Size {
        Size::new(WIDTH as u32, HEIGHT as u32)
    }
}

impl DrawTarget for LiveFrame<'_> {
    type Color = Gray8;
    type Error = core::convert::Infallible;
    fn draw_iter<I: IntoIterator<Item = Pixel<Gray8>>>(&mut self, pixels: I) -> Result<(), Self::Error> {
        let luma = self.luma_mut();
        for Pixel(p, c) in pixels {
            if (p.x as u32) < WIDTH as u32 && (p.y as u32) < HEIGHT as u32 {
                luma[p.y as usize * WIDTH + p.x as usize] = c.luma();
            }
        }
        Ok(())
    }
}

/// A photo, 640 x 480. It lives in the camera's one photo buffer, until the camera is used again.
pub struct Photo<'a> {
    camera: &'a mut Camera,
}

impl Photo<'_> {
    pub fn lens(&self) -> Lens {
        self.camera.lens
    }
    fn buf(&self) -> &PhotoBuf {
        // SAFETY: the capture is stopped, and cannot start while this borrows the Camera.
        unsafe { &*&raw const PHOTO }
    }
    pub fn luma(&self) -> &[u8; PHOTO_WIDTH * PHOTO_HEIGHT] {
        &self.buf().luma
    }
    pub fn chroma(&self) -> &[u8; PHOTO_WIDTH * PHOTO_HEIGHT / 2] {
        &self.buf().chroma
    }
    /// Both planes, to write on the photo before it is saved or printed.
    pub fn planes_mut(&mut self) -> (&mut [u8; PHOTO_WIDTH * PHOTO_HEIGHT], &mut [u8; PHOTO_WIDTH * PHOTO_HEIGHT / 2]) {
        // SAFETY: as above.
        let b = unsafe { &mut *&raw mut PHOTO };
        (&mut b.luma, &mut b.chroma)
    }
    /// Row `y` in colour, `[red, green, blue]` for each pixel (full-range BT.601, as the screen path uses).
    pub fn row_rgb(&self, y: usize, out: &mut [[u8; 3]; PHOTO_WIDTH]) {
        let clamp = |v: i32| v.clamp(0, 255) as u8;
        let luma = &self.luma().as_chunks::<PHOTO_WIDTH>().0[y];
        let chroma = &self.chroma().as_chunks::<PHOTO_WIDTH>().0[y / 2];
        let pairs = out.as_chunks_mut::<2>().0.iter_mut().zip(luma.as_chunks::<2>().0).zip(chroma.as_chunks::<2>().0);
        for ((o, l), &[v, u]) in pairs {
            let (v, u) = (v as i32 - 128, u as i32 - 128);
            let (r, g, b) = ((359 * v) >> 8, (88 * u + 183 * v) >> 8, (454 * u) >> 8);
            for (o, &l) in o.iter_mut().zip(l) {
                let l = l as i32;
                *o = [clamp(l + r), clamp(l - g), clamp(l + b)];
            }
        }
    }
}
