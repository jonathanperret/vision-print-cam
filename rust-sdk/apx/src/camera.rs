//! The two image sensors: a live 320 x 240 picture, and 640 x 480 photos.
//!
//! The register sequences ([`crate::sensor`], [`crate::capture`]) are copied from this camera's own firmware; this module calls them in
//! the order photo-print and Pocket Dimensional 1000 do (photo-print: the C program this was taken from, `re/printer/photo-print.md`).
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
//! **Exposure.** The sensor's auto exposure goes up to 80 ms in a dim room, which blurs what moves and holds the rate at 12
//! pictures a second. For video, [`Camera::set_longest_exposure`] caps it. Off by default; photos are meant to be taken without.
//!
//! Pictures are NV21: a plane of brightness (luma), then a plane of V, U pairs, one for each 2 x 2 pixels.
use crate::println;
use crate::sensor::{self, ACK, IdRead, Phase, SKIPPED, TIMEOUT};
use crate::capture;
use crate::time::{Instant, TICK_HZ};
use core::sync::atomic::{AtomicBool, Ordering};
use jt5295::cache;
use embedded_graphics::{Pixel, draw_target::DrawTarget, geometry::{OriginDimensions, Size}, pixelcolor::{Gray8, GrayColor}};

pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 240;
pub const PHOTO_WIDTH: usize = 640;
pub const PHOTO_HEIGHT: usize = 480;
const FRAME_TIMEOUT_TICKS: u32 = TICK_HZ;
const PHOTO_TIMEOUT_TICKS: u32 = 3 * TICK_HZ / 2;
const RESTARTS: u32 = 2;
/// Digital zoom in tenths: 10 (none) to this, four times.
pub const ZOOM_MAX: u32 = 40;
/// The longest exposure of the sensor's register table (page 1, register 02), in steps of 151 lines of 66.6 us.
const STOCK_EXPOSURE: u8 = 8;
/// Mean brightness under which a capped exposure is let grow by a step, and over which it comes back down.
/// The automatic exposure of a sensor just started raises its gain from the lowest, a step every two pictures: with exposures of 30 ms at most, so
/// 30 pictures a second, it is at its highest after 0.2 s, and after 0.7 s with the longest (camera, a dark room).
const CLIMB_EXPOSURE: u8 = 3;
const CLIMB_MS: u32 = 200;
/// One picture is black after the longest exposure is raised, 80 ms later (camera): left out if it comes within this time.
const RAISED_MS: u32 = 250;
const TOO_DARK: u32 = 50;
const BRIGHT_AGAIN: u32 = 100;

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
static mut LIVE: [LiveBuf; 2] = [const { LiveBuf { luma: [0; WIDTH * HEIGHT], chroma: [0; WIDTH * HEIGHT / 2] } }; 2];
static mut PHOTO: PhotoBuf = PhotoBuf { luma: [0; PHOTO_WIDTH * PHOTO_HEIGHT], chroma: [0; PHOTO_WIDTH * PHOTO_HEIGHT / 2] };
/// The other buffer of [`Camera::poll_video`], taken from the heap at its first use and kept (450 KB: a program with all the big
/// buffers as variables would not fit).
#[cfg(feature = "video")]
static SECOND: core::sync::atomic::AtomicPtr<PhotoBuf> = core::sync::atomic::AtomicPtr::new(core::ptr::null_mut());

/// [`SECOND`], null if the heap has no room for it.
#[cfg(feature = "video")]
fn second() -> *mut PhotoBuf {
    let mut p = SECOND.load(Ordering::Relaxed);
    if p.is_null() {
        // SAFETY: the layout has a size; zeros are a PhotoBuf.
        p = unsafe { alloc::alloc::alloc_zeroed(core::alloc::Layout::new::<PhotoBuf>()) }.cast();
        SECOND.store(p, Ordering::Relaxed);
    }
    p
}

fn live(n: usize) -> *mut LiveBuf {
    unsafe { (&raw mut LIVE).cast::<LiveBuf>().add(n) }
}

static TAKEN: AtomicBool = AtomicBool::new(false);
static CAPTURING: AtomicBool = AtomicBool::new(false);

/// Whether the sensor input is writing pictures into memory. The printer refuses to start while it is.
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
    /// The heap has no room for the shots of [`Camera::take_hdr`].
    #[cfg(feature = "hdr")]
    NoMemory,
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
    pictures: u32,
    errors: u32,
    restarts: u32,
    /// The cap asked for, and the one in the sensor.
    exposure: Option<u8>,
    cap: u8,
    /// Whether the cap may grow in the dark.
    fixed: Option<u16>,
    rewrite: Option<Instant>,
    /// Since when the longest exposure is [`CLIMB_EXPOSURE`], after a start; since when it is the one asked for again.
    climb: Option<Instant>,
    raised: Option<Instant>,
    /// The brightness of the last picture meanwhile.
    light: u32,
    /// The buffer of the last picture given out, while nothing writes into it, and the pictures given out in all.
    latest: Option<usize>,
    given: u32,
    /// Live buffer 0 holds the last picture of [`Camera::poll_zoomed`].
    shrunk: bool,
    /// The capture is filling full-size pictures, for [`Camera::poll_video`].
    #[cfg(feature = "video")]
    full: bool,
    /// The digital zoom in tenths.
    zoom: u32,
    /// That of [`Camera::poll_video`], asked for and in the sensor input.
    #[cfg(feature = "video")]
    video_zoom: (u32, u32),
    /// Which full-size buffer holds the last photo, and whether it still does.
    photo_at: usize,
    kept: bool,
}

/// Gives a buffer to the capture's DMA: nothing of it stays in the data cache.
fn hand_over<T>(buffer: *mut T) {
    cache::flush(buffer as u32, size_of::<T>());
}
fn take_back<T>(buffer: *mut T) {
    cache::invalidate(buffer as u32, size_of::<T>());
}

impl Camera {
    /// The one `Camera`; `None` while another exists. Touches no register.
    pub fn take() -> Option<Camera> {
        if TAKEN.load(Ordering::Relaxed) {
            return None;
        }
        TAKEN.store(true, Ordering::Relaxed);
        Some(Camera { state: State::Off, lens: Lens::Front, armed: None, armed_since: Instant::now(), zoom: 10, kept: false, pictures: 0, errors: 0, restarts: 0, exposure: None, cap: STOCK_EXPOSURE, fixed: None, rewrite: None, climb: None, raised: None, light: 0, latest: None, given: 0, shrunk: false, photo_at: 0, #[cfg(feature = "video")] full: false, #[cfg(feature = "video")] video_zoom: (10, 10) })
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
    /// Error events of the sensor input since the `Camera` was taken.
    pub fn errors(&self) -> u32 {
        self.errors
    }

    /// The longest exposure the sensor may choose, in steps of 10 ms (1 to 8), or `None` for the sensor's own (80 ms). From 3
    /// down the sensor gives 30 pictures a second, 4: 25, 5: 20, 6: 16.6, 8: 12.4 (measured on a sister board with the same
    /// sensor, appotech-sdk's research/camera-controls.md). The gain is already at its most, so in the dark the cap is let grow
    /// a step at a time, up to the sensor's own, and comes back down with the light. Kept over changes of lens; give `None`
    /// back when the video ends. Not tried on this camera yet.
    pub fn set_longest_exposure(&mut self, steps: Option<u8>) {
        self.exposure = steps.map(|n| n.clamp(1, STOCK_EXPOSURE));
        if matches!(self.state, State::Live | State::Paused) && self.fixed.is_none() {
            self.write_exposure(self.exposure.unwrap_or(STOCK_EXPOSURE));
        }
    }
    /// The cap in the sensor now, in steps of 10 ms.
    pub fn exposure_cap(&self) -> u8 {
        self.cap
    }

    /// An exposure of so many lines of 66.6 us, the sensor's automatic exposure off; `None`: automatic again, under the cap of
    /// [`set_longest_exposure`](Self::set_longest_exposure). Kept over changes of lens. Registers as measured on a sister board
    /// with the same sensor (appotech-sdk's research/camera-controls.md); they work on this camera, from 37 to 604 lines tried: the
    /// pictures follow after about 100 ms (../bracket/README.md).
    pub fn set_fixed_exposure(&mut self, lines: Option<u16>) {
        if lines.is_none() && self.fixed.is_none() {
            return;
        }
        self.fixed = lines;
        if matches!(self.state, State::Live | State::Paused) {
            self.apply_exposure();
        }
    }

    /// The exposure the sensor is using now, in lines of 66.6 us: the chosen one, or what the automatic exposure has come to.
    pub fn exposure_lines(&mut self) -> Option<u16> {
        if !matches!(self.state, State::Live | State::Paused) || !select_page(0) {
            return None;
        }
        // the automatic exposure may rewrite the pair between two reads: the high byte again tells
        let high = sensor::reg_read(0x42, 0x03);
        let low = sensor::reg_read(0x42, 0x04);
        let again = sensor::reg_read(0x42, 0x03);
        select_page(1);
        match (high, low, again) {
            (Some(high), Some(low), Some(again)) if high == again => Some(u16::from_be_bytes([high, low])),
            _ => None,
        }
    }

    /// The sensor's automatic white balance on or off, until the sensor is started again (which puts it on). Page 1, register 32,
    /// bit 4, measured on the sister board only (appotech-sdk's research/camera-controls.md): there the colours shifted when it was
    /// put off, so it may go to fixed gains rather than keep those in use. Says whether the sensor took it.
    pub fn set_automatic_white_balance(&mut self, on: bool) -> bool {
        matches!(self.state, State::Live | State::Paused) && switch(4, on)
    }

    fn apply_exposure(&mut self) {
        (self.rewrite, self.climb) = (None, None);
        match self.fixed {
            Some(lines) => {
                self.write_exposure(STOCK_EXPOSURE); // the cap out of the way
                if automatic_exposure(false) && write_lines(lines) {
                    // the last automatic update can land after the switch
                    self.rewrite = Some(Instant::now());
                }
            }
            None => {
                automatic_exposure(true);
                self.write_exposure(self.exposure.unwrap_or(STOCK_EXPOSURE));
            }
        }
    }

    /// Whether the picture is the black one that follows the end of the climb.
    fn black(&mut self, luma: *const u8, len: usize) -> bool {
        if self.raised.is_some_and(|t| t.ms_since() > RAISED_MS) {
            self.raised = None;
        }
        if self.climb.is_none() && self.raised.is_none() {
            return false;
        }
        let before = self.light;
        self.light = brightness(luma, len);
        let black = self.raised.is_some() && self.light * 2 < before;
        if black {
            self.light = before;
        }
        black
    }

    /// The end of a start's climb, and the second write of a fixed exposure, 100 ms after the first.
    fn settle_exposure(&mut self) {
        if self.climb.is_some_and(|t| t.ms_since() >= CLIMB_MS) {
            self.climb = None;
            self.write_exposure(self.exposure.unwrap_or(STOCK_EXPOSURE));
            self.raised = Some(Instant::now());
        }
        if let (Some(at), Some(lines)) = (self.rewrite, self.fixed)
            && at.ms_since() >= 100
        {
            write_lines(lines);
            self.rewrite = None;
        }
    }

    /// Page 1, register 02 (the table and `effect_none_id39` leave page 1 selected).
    fn write_exposure(&mut self, steps: u8) {
        if steps != self.cap && !sensor::printer_supply_high() && sensor::reg_write(0x42, 0xfd, 0x01) == ACK && sensor::reg_write(0x42, 0x02, steps as u32) == ACK {
            self.cap = steps;
        }
    }

    /// Lets a capped exposure grow in the dark. `luma`: the picture just taken.
    fn adapt(&mut self, luma: *const u8, len: usize) {
        let Some(asked) = self.exposure.filter(|_| self.fixed.is_none() && self.climb.is_none()) else { return };
        if self.given % 8 != 0 {
            return;
        }
        let mean = brightness(luma, len);
        if mean < TOO_DARK && self.cap < STOCK_EXPOSURE {
            self.write_exposure(self.cap + 1);
        } else if mean > BRIGHT_AGAIN && self.cap > asked {
            self.write_exposure(self.cap - 1);
        }
    }

    /// The last picture [`poll`](Self::poll) or [`poll_video`](Self::poll_video) gave, to look at again (to show on the screen
    /// what has been encoded, say). `None` when its buffer has been taken back.
    pub fn latest(&self) -> Option<Latest<'_>> {
        let n = self.latest?;
        #[cfg(feature = "video")]
        if self.full {
            let b = if n == 0 { &raw const PHOTO } else { SECOND.load(Ordering::Relaxed).cast_const() };
            // SAFETY: the capture fills the other buffer, and cannot be re-armed while this borrows the Camera.
            let b = unsafe { &*b };
            return Some(Latest { luma: &b.luma, chroma: &b.chroma, width: PHOTO_WIDTH, number: self.given, lens: self.lens });
        }
        // SAFETY: as above.
        let b = unsafe { &*live(n) };
        Some(Latest { luma: &b.luma, chroma: &b.chroma, width: WIDTH, number: self.given, lens: self.lens })
    }

    /// Starts one lens (the other goes to sleep) and the live picture. Takes 0.17 s; the first picture comes 0.06 s later. In a dark room the pictures are
    /// nearly black at first, while the sensor finds its exposure: 0.3 to 0.4 s.
    pub fn start(&mut self, lens: Lens) -> Result<(), CameraError> {
        self.start_and(lens, &mut || {})
    }
    /// [`start`](Self::start), calling `between` again and again meanwhile, to show something: in the sensor's waits (0.2 s in all) and while its
    /// registers are written (0.1 s, 21 calls). What it takes there makes the start longer.
    pub fn start_and(&mut self, lens: Lens, between: &mut dyn FnMut()) -> Result<(), CameraError> {
        self.restarts = 0;
        self.start_sensor(lens, between)
    }

    fn start_sensor(&mut self, lens: Lens, between: &mut dyn FnMut()) -> Result<(), CameraError> {
        self.lens = lens;
        let r = self.bring_up(lens as u32, between);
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

    /// photo-print's `sensor_start`: the stock sensor switch 0x02049570, without its wait of 400 ms before the capture (0x02049634): the pictures
    /// are the same without it, and as soon good (camera, both lenses).
    fn bring_up(&mut self, index: u32, between: &mut dyn FnMut()) -> Result<(), CameraError> {
        if sensor::printer_supply_high() {
            return Err(CameraError::HeadSupplyOn);
        }
        self.capture_off();
        let mut first_stop = Phase { result: SKIPPED, status: 0 };
        sensor::select(index, between);
        sensor::bus_setup(&mut first_stop, between);
        let mut id = 0;
        for profile in &sensor::PROFILES {
            let mut r = IdRead::new();
            sensor::id_read(profile, &mut r, between);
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
        let (pair, result) = sensor::program_id39(between);
        if result != ACK {
            return Err(CameraError::Setup { pair });
        }
        sensor::mclk_id39();
        sensor::dvp_pins();
        capture::dvp_setup_id39();
        self.arm_first();
        let orientation = sensor::orientation_id39(index);
        capture::enable();
        capture::disable();
        let effect = sensor::effect_none_id39();
        if orientation != ACK || effect != ACK {
            println!("apx: camera: a write after the register table was not acknowledged; going on");
        }
        self.cap = STOCK_EXPOSURE; // the table's
        (self.climb, self.raised, self.light) = (None, None, 0);
        let asked = self.exposure.unwrap_or(STOCK_EXPOSURE);
        if self.fixed.is_some() {
            self.apply_exposure();
        } else {
            self.write_exposure(asked.min(CLIMB_EXPOSURE));
            self.climb = (asked > CLIMB_EXPOSURE).then(Instant::now);
        }
        self.capture_on();
        Ok(())
    }

    /// The scaler at 320 x 240, filling live buffer 0.
    fn arm_first(&mut self) {
        (self.latest, self.shrunk) = (None, false);
        hand_over(live(0));
        hand_over(live(1));
        let source = self.source();
        unsafe { capture::scaled_start_part(&raw mut (*live(0)).luma as *mut u8, &raw mut (*live(0)).chroma as *mut u8, WIDTH as u32, HEIGHT as u32, WIDTH as u32, source) };
    }
    /// The part of the sensor's picture the zoom of [`set_video_zoom`](Self::set_video_zoom) takes, for a capture that starts.
    fn source(&mut self) -> capture::Part {
        #[cfg(feature = "video")]
        {
            self.video_zoom.1 = self.video_zoom.0;
            part(self.video_zoom.0)
        }
        #[cfg(not(feature = "video"))]
        capture::WHOLE
    }
    /// Between two pictures: the zoom, if it has changed.
    fn follow_zoom(&mut self, _width: usize, _height: usize) {
        #[cfg(feature = "video")]
        if self.video_zoom.0 != self.video_zoom.1 {
            capture::set_part(self.source(), _width as u32, _height as u32);
        }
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
        capture::clock_on();
        capture::disable();
        capture::scaled_off();
        self.armed = None;
        CAPTURING.store(false, Ordering::Relaxed);
        #[cfg(feature = "video")]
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
        self.settle_exposure();
        #[cfg(feature = "video")]
        if self.full {
            self.capture_off();
            self.arm_first();
            self.capture_on();
        }
        if let Some(done) = self.armed {
            let status = self.status();
            if status & capture::STATUS_SCALED_DONE != 0 && !capture::armed() {
                capture::ack(status & !capture::STATUS_ERRORS);
                take_back(live(done));
                if self.black(unsafe { &raw const (*live(done)).luma } as *const u8, WIDTH * HEIGHT) {
                    // the same buffer again: the picture before stays the latest
                    hand_over(live(done));
                    self.arm(done);
                    return None;
                }
                self.follow_zoom(WIDTH, HEIGHT);
                // The other buffer is free: a LiveFrame borrows the Camera, so none is out while this runs.
                self.arm(done ^ 1);
                self.pictures += 1;
                (self.latest, self.given) = (Some(done), self.given.wrapping_add(1));
                self.adapt(unsafe { &raw const (*live(done)).luma } as *const u8, WIDTH * HEIGHT);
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
                let _ = self.start_sensor(self.lens, &mut || {});
            } else {
                println!("apx: camera: no picture, restarts used");
                self.capture_off();
                self.state = State::Failed(CameraError::NoPicture);
            }
        }
    }

    /// A new picture at 640 x 480, if one has come since the last call: [`poll`](Self::poll) at full size, for video and the
    /// webcam. The pictures go in turn to two buffers, and the capture fills one while the program works on the other, so a program
    /// that is done within a frame's time gets every picture of the sensor (about 12 a second).
    /// [`poll`](Self::poll) goes back to the small live pictures.
    #[cfg(feature = "video")]
    pub fn poll_video(&mut self) -> Option<VideoFrame<'_>> {
        let other = second();
        if other.is_null() {
            return None;
        }
        let buffer = |n: usize| if n == 0 { &raw mut PHOTO } else { other };
        let parts = |b: *mut PhotoBuf| unsafe { (&raw mut (*b).luma as *mut u8, &raw mut (*b).chroma as *mut u8) };
        if self.state != State::Live {
            return None;
        }
        self.settle_exposure();
        if !self.full {
            crate::display::wait_idle();
            self.capture_off();
            self.latest = None;
            self.kept &= self.photo_at != 0;
            hand_over(buffer(0));
            let (luma, chroma) = parts(buffer(0));
            let source = self.source();
            unsafe { capture::scaled_start_part(luma, chroma, PHOTO_WIDTH as u32, PHOTO_HEIGHT as u32, PHOTO_WIDTH as u32, source) };
            self.capture_on();
            self.full = true;
        }
        if let Some(done) = self.armed {
            let status = self.status();
            if status & capture::STATUS_SCALED_DONE != 0 && !capture::armed() {
                capture::ack(status & !capture::STATUS_ERRORS);
                take_back(buffer(done));
                if self.black(parts(buffer(done)).0, PHOTO_WIDTH * PHOTO_HEIGHT) {
                    // as in `poll`
                    hand_over(buffer(done));
                    let (luma, chroma) = parts(buffer(done));
                    unsafe { capture::rearm(luma, chroma) };
                    self.armed_since = Instant::now();
                    return None;
                }
                self.follow_zoom(PHOTO_WIDTH, PHOTO_HEIGHT);
                let next = buffer(done ^ 1);
                self.kept &= self.photo_at != done ^ 1;
                hand_over(next);
                let (luma, chroma) = parts(next);
                unsafe { capture::rearm(luma, chroma) };
                (self.armed, self.armed_since) = (Some(done ^ 1), Instant::now());
                self.pictures += 1;
                self.shrunk = false;
                (self.latest, self.given) = (Some(done), self.given.wrapping_add(1));
                self.adapt(unsafe { &raw const (*buffer(done)).luma } as *const u8, PHOTO_WIDTH * PHOTO_HEIGHT);
                // SAFETY: the capture fills the other buffer, and cannot be re-armed while the frame borrows the Camera.
                return Some(VideoFrame { buf: unsafe { &*buffer(done) }, _camera: self });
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
        self.latest = None;
        (self.kept, self.photo_at) = (false, 0);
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
        if !ok {
            return Err(CameraError::NoPicture);
        }
        self.enlarge_photo();
        Ok(Photo { camera: self })
    }

    /// Takes three photos two stops apart and makes one of them ([`crate::hdr`]), which shows both what is bright and what is dark; then as
    /// after [`take_photo`](Self::take_photo). The camera should be held still for the first part, about half a second; `shot` is called
    /// when that is over. The middle exposure is the one in use, or a quarter of the longest if four times it would be longer than that.
    #[cfg(feature = "hdr")]
    pub fn take_hdr(&mut self, shot: &mut dyn FnMut()) -> Result<(Photo<'_>, HdrReport), CameraError> {
        match self.state {
            State::Live | State::Paused => {}
            State::Off => return Err(CameraError::NotStarted),
            State::Failed(e) => return Err(e),
        }
        if sensor::printer_supply_high() {
            return Err(CameraError::HeadSupplyOn);
        }
        let layout = core::alloc::Layout::new::<PhotoBuf>();
        let long = second();
        // SAFETY: the layout has a size.
        let short = if long.is_null() { long } else { unsafe { alloc::alloc::alloc_zeroed(layout) }.cast::<PhotoBuf>() };
        if short.is_null() {
            return Err(CameraError::NoMemory);
        }
        crate::display::wait_idle();
        self.capture_off();
        self.latest = None;
        (self.kept, self.photo_at) = (false, 0);
        let result = self.hdr_shots([&raw mut PHOTO, long, short]);
        self.capture_off();
        self.state = State::Paused;
        let result = result.map(|mut report| {
            shot();
            let from = Instant::now();
            // SAFETY: three buffers, and the capture is off.
            let (middle, long, short) = unsafe { (&mut *(&raw mut PHOTO), &*long, &*short) };
            let others = [long, short].map(|b| crate::hdr::Shot { luma: &b.luma, chroma: &b.chroma });
            report.moved = crate::hdr::merge(&mut middle.luma, &mut middle.chroma, others, &mut crate::service).moved;
            report.merge_ms = from.ms_since();
            report
        });
        // SAFETY: allocated above, and nothing writes into it any more.
        unsafe { alloc::alloc::dealloc(short.cast(), layout) };
        let report = result?;
        self.enlarge_photo();
        Ok((Photo { camera: self }, report))
    }

    /// The shots of [`take_hdr`](Self::take_hdr) into `[middle, long, short]`; the exposure is then as before.
    #[cfg(feature = "hdr")]
    fn hdr_shots(&mut self, [middle, long, short]: [*mut PhotoBuf; 3]) -> Result<HdrReport, CameraError> {
        let from = Instant::now();
        let used = (0..5).find_map(|_| self.exposure_lines()).ok_or(CameraError::NoPicture)?;
        let longest = (used as u32 * 4).clamp(64, HDR_LONGEST) as u16;
        let lines = [longest / 4, longest, longest / 16];
        let before = self.fixed;
        let mut report = HdrReport { used, lines, frames: [0; 3], brightness: [0; 3], shots_ms: 0, merge_ms: 0, moved: [(0, 0); 2] };
        let mut last = None;
        let mut ok = true;
        for (n, buffer) in [middle, long, short].into_iter().enumerate() {
            hand_over(buffer);
            let (luma, chroma) = unsafe { (&raw mut (*buffer).luma as *mut u8, &raw mut (*buffer).chroma as *mut u8) };
            if n == 0 {
                unsafe { capture::scaled_start(luma, chroma, PHOTO_WIDTH as u32, PHOTO_HEIGHT as u32, PHOTO_WIDTH as u32) };
                CAPTURING.store(true, Ordering::Relaxed);
                capture::enable();
            }
            // the exposure in use is not sent again for the first shot
            let changed = n != 0 || used.abs_diff(lines[0]) > 4;
            if changed {
                self.set_fixed_exposure(Some(lines[n]));
            }
            if n != 0 {
                unsafe { capture::rearm(luma, chroma) };
            }
            let sent = Instant::now();
            let mut old = last;
            let mut previous = None::<u32>;
            loop {
                if !self.wait_photo() {
                    ok = false;
                    break;
                }
                report.frames[n] += 1;
                let mean = band_brightness(buffer);
                // before the first shot nothing was measured: the first frame still has the exposure of before
                let first = *old.get_or_insert(mean);
                let steady = previous.is_some_and(|p| p.abs_diff(mean) <= 10 + mean / 40);
                let new = !changed || first.abs_diff(mean) > 20 + first / 10;
                if steady && new || sent.ms_since() >= HDR_WAIT_MS {
                    (last, report.brightness[n]) = (Some(mean), mean);
                    break;
                }
                previous = Some(mean);
                self.settle_exposure();
                unsafe { capture::rearm(luma, chroma) };
            }
            take_back(buffer);
        }
        self.set_fixed_exposure(before);
        report.shots_ms = from.ms_since();
        if ok { Ok(report) } else { Err(CameraError::NoPicture) }
    }

    /// The newest picture of [`Camera::poll_zoomed`] as a photo, at once: the one on the screen. `None` if there is none. It is
    /// good until the next `poll`: save or print it before.
    #[cfg(feature = "video")]
    pub fn shoot(&mut self) -> Option<Photo<'_>> {
        if self.state != State::Live || !self.full {
            return None;
        }
        self.photo_at = self.latest.take()?;
        self.enlarge_photo();
        Some(Photo { camera: self })
    }

    /// The zoom, done on the photo in place.
    fn enlarge_photo(&mut self) {
        if self.zoom > 10 {
            // SAFETY: nothing writes into this buffer: the capture is stopped, or fills the other one.
            let photo = unsafe { &mut *full_buffer(self.photo_at) };
            let ((x, w), (y, h)) = window(self.zoom);
            enlarge::<1>(&mut photo.luma, PHOTO_WIDTH, PHOTO_HEIGHT, x, y, w, h);
            enlarge::<2>(&mut photo.chroma, PHOTO_WIDTH / 2, PHOTO_HEIGHT / 2, x / 2, y / 2, w / 2, h / 2);
        }
        self.kept = true;
    }

    /// The last photo taken, again: until the capture writes full-size pictures over it.
    pub fn last_photo(&mut self) -> Option<Photo<'_>> {
        if !self.kept {
            return None;
        }
        Some(Photo { camera: self })
    }

    pub fn zoom(&self) -> u32 {
        self.zoom
    }
    /// The middle of the sensor's picture, enlarged `tenths` / 10 times, 10 to [`ZOOM_MAX`]: in [`Camera::poll_zoomed`]'s live
    /// pictures and in photos.
    pub fn set_zoom(&mut self, tenths: u32) {
        self.zoom = tenths.clamp(10, ZOOM_MAX);
    }

    /// The zoom of [`poll_video`](Self::poll_video)'s and [`poll`](Self::poll)'s pictures, in tenths, 10 to [`ZOOM_MAX`]: the sensor input enlarges the middle of the sensor's
    /// picture itself, at no cost to the program. Kept over changes of lens. Apart from [`set_zoom`](Self::set_zoom), and to be 10 for
    /// [`poll_zoomed`](Self::poll_zoomed).
    #[cfg(feature = "video")]
    pub fn set_video_zoom(&mut self, tenths: u32) {
        self.video_zoom.0 = tenths.clamp(10, ZOOM_MAX);
    }
    #[cfg(feature = "video")]
    pub fn video_zoom(&self) -> u32 {
        self.video_zoom.0
    }

    /// [`poll`](Self::poll) with the zoom, and with the sensor giving its full 640 x 480 all the time, so that [`Camera::shoot`]
    /// takes a photo without a pause: the live picture is made from the middle of each.
    #[cfg(feature = "video")]
    pub fn poll_zoomed(&mut self) -> Option<LiveFrame<'_>> {
        let zoom = self.zoom;
        self.poll_video()?;
        let n = self.latest?;
        // SAFETY: the capture fills the other buffer until the next poll; in full size it writes no live buffer.
        let (from, to) = unsafe { (&*full_buffer(n), &mut *live(0)) };
        let ((x, w), (y, h)) = window(zoom);
        shrink::<1>(&from.luma, PHOTO_WIDTH, x, y, w, h, &mut to.luma, WIDTH, HEIGHT);
        shrink::<2>(&from.chroma, PHOTO_WIDTH / 2, x / 2, y / 2, w / 2, h / 2, &mut to.chroma, WIDTH / 2, HEIGHT / 2);
        self.shrunk = true;
        Some(LiveFrame { n: 0, camera: self })
    }
    /// The last picture [`poll_zoomed`](Self::poll_zoomed) gave, with what was drawn on it: brightness and colour. `None` once another one came
    /// or the capture started again.
    #[cfg(feature = "video")]
    pub fn zoomed(&self) -> Option<(&[u8; WIDTH * HEIGHT], &[u8; WIDTH * HEIGHT / 2])> {
        // SAFETY: the capture writes in the live buffers after `arm_first` only, which clears `shrunk`.
        self.shrunk.then(|| unsafe { (&(*live(0)).luma, &(*live(0)).chroma) })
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

/// The longest exposure of [`Camera::take_hdr`]: 80 ms, the automatic exposure's own longest.
#[cfg(feature = "hdr")]
const HDR_LONGEST: u32 = 1201;
/// A shot is taken as it is after so long, if its brightness does not tell that the new exposure is there (a scene all white or black).
#[cfg(feature = "hdr")]
const HDR_WAIT_MS: u32 = 450;

/// What [`Camera::take_hdr`] did; shots are in the order taken: middle, long, short.
#[cfg(feature = "hdr")]
#[derive(Clone, Copy, Debug)]
pub struct HdrReport {
    /// The exposure in use before, and those of the shots, in lines of 66.6 us.
    pub used: u16,
    pub lines: [u16; 3],
    /// Frames waited for, and the brightness of the one kept, in tenths.
    pub frames: [u32; 3],
    pub brightness: [u32; 3],
    pub shots_ms: u32,
    pub merge_ms: u32,
    /// How far the long and the short shot were moved onto the middle one: down, right.
    pub moved: [(i32, i32); 2],
}

/// The mean brightness of 16 rows of a picture just captured, in tenths. Only those rows go through the data cache, so that the capture can
/// be armed again within the 1.3 ms between two frames.
#[cfg(feature = "hdr")]
fn band_brightness(buffer: *mut PhotoBuf) -> u32 {
    let mut sum = 0;
    for y in (15..PHOTO_HEIGHT).step_by(30) {
        // SAFETY: a row inside the buffer, which the capture has finished; rows are 640 bytes, whole cache lines.
        unsafe {
            let row = (&raw mut (*buffer).luma).cast::<u8>().add(y * PHOTO_WIDTH);
            cache::invalidate(row as u32, PHOTO_WIDTH);
            sum += (0..PHOTO_WIDTH).step_by(5).map(|x| *row.add(x) as u32).sum::<u32>();
            cache::invalidate(row as u32, PHOTO_WIDTH);
        }
    }
    sum * 10 / (16 * (PHOTO_WIDTH as u32 / 5))
}

// The sensor's registers are in pages (register fd); everything here leaves page 1 selected, as the register table does. The
// I2C pins are the print head's: nothing is sent while its supply is on.
/// The mean of a picture just taken, from one dot in 331.
fn brightness(luma: *const u8, len: usize) -> u32 {
    let (mut sum, mut count) = (0u32, 0u32);
    for at in (0..len).step_by(331) {
        // SAFETY: inside the picture, which nothing writes.
        sum += unsafe { *luma.add(at) } as u32;
        count += 1;
    }
    sum / count.max(1)
}
fn select_page(page: u32) -> bool {
    !sensor::printer_supply_high() && sensor::reg_write(0x42, 0xfd, page) == ACK
}
/// Page 1, register 32: bit 0 the automatic exposure, bit 4 the automatic white balance.
fn switch(bit: u32, on: bool) -> bool {
    if !select_page(1) {
        return false;
    }
    let now = sensor::reg_read(0x42, 0x32).unwrap_or(0x15); // the table's value
    sensor::reg_write(0x42, 0x32, (now & !(1 << bit) | (on as u8) << bit) as u32) == ACK
}
fn automatic_exposure(on: bool) -> bool {
    switch(0, on)
}
/// Page 0, registers 03 and 04.
fn write_lines(lines: u16) -> bool {
    let [high, low] = lines.to_be_bytes();
    let ok = select_page(0) && sensor::reg_write(0x42, 0x03, high as u32) == ACK && sensor::reg_write(0x42, 0x04, low as u32) == ACK;
    select_page(1);
    ok
}

/// (first column, columns), (first line, lines) of the sensor's picture at a zoom.
fn window(zoom: u32) -> ((usize, usize), (usize, usize)) {
    let w = (PHOTO_WIDTH * 10 / zoom as usize) & !3;
    let h = (PHOTO_HEIGHT * 10 / zoom as usize) & !3;
    (((PHOTO_WIDTH - w) / 2 & !1, w), ((PHOTO_HEIGHT - h) / 2 & !1, h))
}

/// [`window`] for the sensor input.
#[cfg(feature = "video")]
fn part(zoom: u32) -> capture::Part {
    let ((x, w), (y, h)) = window(zoom);
    ((x as u32, w as u32), (y as u32, h as u32))
}

/// The `w` x `h` part at (x, y) of a `width` x `height` plane of `N`-byte pixels, enlarged to the whole plane, in place: the part is
/// moved to the start, then read back to front with the source rows of the line kept aside. Bilinear in quarters of a pixel,
/// without a multiplication for a pixel, and four pixels at a time where two rows are mixed: the live picture waits for this.
fn enlarge<const N: usize>(plane: &mut [u8], width: usize, height: usize, x: usize, y: usize, w: usize, h: usize) {
    const WORDS: usize = PHOTO_WIDTH / 4;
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
    /// The bytes of two words averaged, rounded up.
    #[inline(always)]
    fn half(a: u32, b: u32) -> u32 {
        (a | b) - (((a ^ b) >> 1) & 0x7f7f_7f7f)
    }
    let bytes = w * N;
    let (mut rows, mut held) = ([[0u32; WORDS]; 2], [usize::MAX; 2]);
    // one pixel more than a row, so that the last column has a right neighbour
    let mut between = [0u32; WORDS + 1];
    for out in (0..height).rev() {
        let at = (out * h * 4 / height).min((h - 1) * 4);
        let (top, quarters) = (at / 4, at % 4);
        let bottom = (top + 1).min(h - 1);
        for line in [top, bottom] {
            if held[line & 1] != line {
                // SAFETY: a row of words is 640 bytes, and `bytes` no more.
                let to = unsafe { core::slice::from_raw_parts_mut(rows[line & 1].as_mut_ptr() as *mut u8, bytes) };
                to.copy_from_slice(&plane[line * stride..line * stride + bytes]);
                held[line & 1] = line;
            }
        }
        let (a, b) = (&rows[top & 1][..bytes / 4], &rows[bottom & 1][..bytes / 4]);
        let pairs = between.iter_mut().zip(a).zip(b);
        match quarters {
            0 => pairs.for_each(|((v, &a), _)| *v = a),
            1 => pairs.for_each(|((v, &a), &b)| *v = half(a, half(a, b))),
            2 => pairs.for_each(|((v, &a), &b)| *v = half(a, b)),
            _ => pairs.for_each(|((v, &a), &b)| *v = half(half(a, b), b)),
        }
        // SAFETY: WORDS + 1 words are that many bytes.
        let between = unsafe { core::slice::from_raw_parts_mut(between.as_mut_ptr() as *mut u8, 4 * (WORDS + 1)) };
        between.copy_within(bytes - N..bytes, bytes);
        let line = &mut plane[out * stride..(out + 1) * stride];
        let (mut to, source) = (line.as_mut_ptr(), between.as_ptr());
        for &c in &columns[..width] {
            let (left, fx) = ((c / 4) as usize, c % 4);
            for i in 0..N {
                // SAFETY: `left` is at most w - 1, `between` has w + 1 pixels, and `line` `width` of them.
                unsafe {
                    let (a, b) = (*source.add(left * N + i) as u32, *source.add(left * N + N + i) as u32);
                    let mean = (a + b + 1) >> 1;
                    *to = match fx {
                        0 => a,
                        1 => (a + mean) >> 1,
                        2 => mean,
                        _ => (mean + b + 1) >> 1,
                    } as u8;
                    to = to.add(1);
                }
            }
        }
    }
}

fn full_buffer(n: usize) -> *mut PhotoBuf {
    #[cfg(feature = "video")]
    if n != 0 {
        return SECOND.load(Ordering::Relaxed);
    }
    let _ = n;
    &raw mut PHOTO
}

/// The `w` x `h` part at (x, y) of a plane `stride` pixels of `N` bytes wide, to an `out_w` x `out_h` plane: each pixel the
/// nearest one. A live picture has to be done between two frames.
#[cfg(feature = "video")]
#[allow(clippy::too_many_arguments)]
fn shrink<const N: usize>(from: &[u8], stride: usize, x: usize, y: usize, w: usize, h: usize, to: &mut [u8], out_w: usize, out_h: usize) {
    let from = from.as_chunks::<N>().0;
    let mut columns = [0u16; WIDTH];
    for (i, c) in columns[..out_w].iter_mut().enumerate() {
        *c = (x + i * w / out_w) as u16;
    }
    for (line, out) in to.as_chunks_mut::<N>().0.chunks_exact_mut(out_w).take(out_h).enumerate() {
        let row = &from[(y + line * h / out_h) * stride..][..stride];
        for (o, &c) in out.iter_mut().zip(&columns) {
            *o = row[c as usize];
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

/// [`Camera::latest`]: NV21, `width` 320 (240 lines) or 640 (480 lines).
pub struct Latest<'a> {
    pub luma: &'a [u8],
    pub chroma: &'a [u8],
    pub width: usize,
    /// Goes up by one for each picture the camera gives.
    pub number: u32,
    pub lens: Lens,
}

/// A picture of [`Camera::poll_video`], 640 x 480.
#[cfg(feature = "video")]
pub struct VideoFrame<'a> {
    buf: &'a PhotoBuf,
    _camera: &'a mut Camera,
}

#[cfg(feature = "video")]
impl VideoFrame<'_> {
    pub fn luma(&self) -> &[u8; PHOTO_WIDTH * PHOTO_HEIGHT] {
        &self.buf.luma
    }
    pub fn chroma(&self) -> &[u8; PHOTO_WIDTH * PHOTO_HEIGHT / 2] {
        &self.buf.chroma
    }
    /// The picture at half size into the screen's [`crate::jpeg::Picture`], to show what is being filmed.
    #[cfg(feature = "jpeg")]
    pub fn preview(&self, out: &mut crate::jpeg::Picture) {
        let (luma, chroma) = out.planes_mut_both();
        for (o, rows) in luma.as_chunks_mut::<WIDTH>().0.iter_mut().zip(self.buf.luma.as_chunks::<{ 2 * PHOTO_WIDTH }>().0) {
            for (o, l) in o.iter_mut().zip(rows[..PHOTO_WIDTH].as_chunks::<2>().0) {
                *o = l[0];
            }
        }
        for (o, rows) in chroma.as_chunks_mut::<WIDTH>().0.iter_mut().zip(self.buf.chroma.as_chunks::<{ 2 * PHOTO_WIDTH }>().0) {
            for (o, c) in o.as_chunks_mut::<2>().0.iter_mut().zip(rows[..PHOTO_WIDTH].as_chunks::<4>().0) {
                *o = [c[0], c[1]];
            }
        }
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
        // SAFETY: nothing writes into this buffer while the Photo borrows the Camera.
        unsafe { &*full_buffer(self.camera.photo_at) }
    }
    /// Both planes, to write on the photo before it is saved or printed.
    pub fn planes_mut(&mut self) -> (&mut [u8; PHOTO_WIDTH * PHOTO_HEIGHT], &mut [u8; PHOTO_WIDTH * PHOTO_HEIGHT / 2]) {
        // SAFETY: as above.
        let b = unsafe { &mut *full_buffer(self.camera.photo_at) };
        (&mut b.luma, &mut b.chroma)
    }
    pub fn luma(&self) -> &[u8; PHOTO_WIDTH * PHOTO_HEIGHT] {
        &self.buf().luma
    }
    pub fn chroma(&self) -> &[u8; PHOTO_WIDTH * PHOTO_HEIGHT / 2] {
        &self.buf().chroma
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
