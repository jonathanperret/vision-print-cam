//! The screen: an NV3030B panel of 240 x 320 on the LCD controller's 8-bit bus (SPRs 0xa800.., clock gate 0x8840 bit 25), fed with NV21 pictures
//! by the compositor (0xc800.., clock gate bit 7), which reads them from RAM and turns them into RGB565. The stock firmware's set-up is at 0x02034b0c;
//! it sends a frame at each tearing-effect (TE) event from its interrupts, here the same events are polled.
use crate::{cache, global::Global, pmic, println, service, spr, spr::fixed, time, time::Deadline};
use core::arch::asm;

/// The panel's own size, [`Order::Panel`].
pub const PANEL_WIDTH: u32 = 240;
pub const PANEL_HEIGHT: u32 = 320;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Off,
    /// In [`start`].
    Initializing,
    Ready,
    /// A picture is being sent.
    Busy,
    /// The controller did not answer. [`start`] tries again.
    Error,
}

/// How the pixels of a picture follow each other on the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// 240 x 320, as the panel is refreshed: held normally, its origin is at the top right, the lines go down and follow each other to the left.
    /// The only order in which a picture can be sent without a tear ([`send_untorn`]); [`crate::rotate`] turns one into it.
    Panel,
    /// 320 x 240, as the camera is held: from the top left, rows to the right. The panel turns it, and it can show a tear.
    Landscape,
}
impl Order {
    fn size(self) -> (u32, u32) {
        match self {
            Order::Panel => (PANEL_WIDTH, PANEL_HEIGHT),
            Order::Landscape => (PANEL_HEIGHT, PANEL_WIDTH),
        }
    }
    fn madctl(self) -> u8 {
        match self {
            Order::Panel => 0x00,
            Order::Landscape => 0xa0,
        }
    }
}

/// The TE line (PE3). Times in ticks of 1/32768 s.
#[derive(Clone, Copy, Debug, Default)]
pub struct TeInfo {
    pub enabled: bool,
    /// Pictures sent from an event, and sent without since none came.
    pub synced: u32,
    pub timeouts: u32,
    pub last_wait_ticks: u32,
    pub max_wait_ticks: u32,
    /// As [`set_te_sync`] measured it; 0 if it saw no event.
    pub period_ticks: u32,
    /// When the last one seen came.
    pub at: u32,
}

#[derive(Clone, Copy)]
struct Lcd {
    state: State,
    order: Order,
    /// By when the transfer that runs must be done. None: there is none, or [`send`] is still setting it up.
    running: Option<Deadline>,
    /// The transfer is set up and timer 2's interrupt starts it, at this tick ([`send_untorn`]).
    from: Option<u32>,
    started: u32,
    last_transfer: u32,
    transfers: u32,
    timeouts: u32,
    /// A picture has been sent since the start. The panel keeps its memory over a reset: lit before, it would show the last program's.
    drawn: bool,
    /// What the program asked for.
    light: bool,
    te: TeInfo,
    te_misses: u32,
}
static LCD: Global<Lcd> = Global::new(Lcd {
    state: State::Off,
    order: Order::Landscape,
    running: None,
    from: None,
    started: 0,
    last_transfer: 0,
    transfers: 0,
    timeouts: 0,
    drawn: false,
    light: true,
    te: TeInfo { enabled: false, synced: 0, timeouts: 0, last_wait_ticks: 0, max_wait_ticks: 0, period_ticks: 0, at: 0 },
    te_misses: 0,
});
/// What [`stay_lit`] and [`already_up`] asked for.
static STAY_LIT: Global<bool> = Global::new(false);
/// What [`measure_on_the_way`] asked for.
static MEASURE: Global<bool> = Global::new(false);
static ALREADY_UP: Global<bool> = Global::new(false);
static KNOWN_PERIOD: Global<Option<u32>> = Global::new(None);

pub fn state() -> State {
    LCD.get().state
}
/// Pictures sent since the program began.
pub fn transfers() -> u32 {
    LCD.get().transfers
}
/// Times the controller did not answer.
pub fn timeouts() -> u32 {
    LCD.get().timeouts
}
/// How long the last picture took, the wait for the TE event included.
pub fn last_transfer_ticks() -> u32 {
    LCD.get().last_transfer
}
pub fn te_info() -> TeInfo {
    LCD.get().te
}
pub fn order() -> Order {
    LCD.get().order
}
/// For the pictures sent from now on. False while one is being sent, or before the start.
pub fn set_order(order: Order) -> bool {
    LCD.with(|l| {
        let ready = l.state == State::Ready;
        if ready {
            l.order = order;
        }
        ready
    })
}

// ------------------------------------------------------------------ the panel

/// The stock table (flash 0x7e884): command, data. One entry differs, see the end.
const PANEL: &[(u8, &[u8])] = &[
    (0xfd, &[0x06, 0x08]),
    (0x61, &[0x07, 0x04]),
    (0x62, &[0x00, 0x04, 0x40]),
    (0x65, &[0x08, 0x10, 0x21]),
    (0x66, &[0x08, 0x10, 0x21]),
    (0x67, &[0x21, 0x40]),
    (0x68, &[0x9f, 0x30, 0x2a, 0x21]),
    (0xb1, &[0x0f, 0x02, 0x04]),
    (0xb4, &[0x01]),
    (0xb5, &[0x02, 0x02, 0x0a, 0x14]),
    (0xb6, &[0x44, 0x00, 0x9f, 0x00, 0x02]),
    (0xe6, &[0x00, 0xff]),
    (0xe7, &[0x01, 0x04, 0x03, 0x03, 0x00, 0x12]),
    (0xe8, &[0x00, 0x50, 0x00]),
    (0xec, &[0x52]),
    (0xdf, &[0x11]),
    (0xe0, &[0x04, 0x05, 0x0c, 0x0f, 0x0e, 0x10, 0x0f, 0x16]),
    (0xe3, &[0x16, 0x10, 0x10, 0x0d, 0x0e, 0x09, 0x04, 0x05]),
    (0xe1, &[0x2f, 0x76]),
    (0xe4, &[0x75, 0x2f]),
    (0xe2, &[0x26, 0x1f, 0x23, 0x36, 0x38, 0x3f]),
    (0xe5, &[0x3f, 0x3a, 0x36, 0x20, 0x27, 0x26]),
    (0xf6, &[0x01, 0x30]),
    (0xf1, &[0x01, 0x01, 0x02]),
    (0xfd, &[0xfa, 0xfc]),
    (0x3a, &[0x55]), // RGB565
    (0x35, &[0x00]), // the TE line on
    (0x36, &[0x00]),
    (0x11, &[]), // out of sleep
    // Stock: 0x21, inversion on, with bit 31 of PACKING. With 0x20 and that bit clear the colours are true (seen on the camera).
    (0x20, &[]),
    (0x29, &[]), // on
];
/// How the controller cuts a pixel into bytes (0xa85c). Stock: 0x82100008, see the table.
const PACKING: u32 = 0x0210_0008;

/// Stock 0x02027314 with 200, before each byte.
fn settle() {
    for _ in 0..200 {
        unsafe { asm!("l.nop", options(nomem, nostack)) };
    }
}
/// One byte by hand: PE2 tells the panel whether it is a command (stock 0x020301cc) or data (0x02030230).
fn byte(value: u8, data: bool) -> bool {
    if data {
        fixed::set::<0x8010>(4)
    } else {
        fixed::clear::<0x8010>(4)
    }
    settle();
    fixed::write::<0xa858>(value as u32);
    time::wait_while(164, || fixed::read::<0xa804>() & 0x8000_0000 == 0)
}
fn command(code: u8, data: &[u8]) -> bool {
    byte(code, false) && data.iter().all(|&d| byte(d, true))
}
/// The reset line is an output of the SoC's own (stock 0x0202be60, supply output 2).
fn reset_line(high: bool) {
    if high {
        spr::set(0x886c, 3);
        spr::clear(0x8874, 0x100);
        spr::update(0x886c, 0x3800_0400, 0x1000_0400);
    } else {
        spr::clear(0x886c, 0x400);
        spr::set(0x8874, 0x100);
    }
}
fn light(on: bool) {
    if pmic::update(0x54, 0x40, if on { 0x40 } else { 0 }).is_none() {
        println!("lcd: the PMIC does not answer");
    }
}
/// Turns the backlight on or off. On, it waits for the first picture.
pub fn backlight(on: bool) {
    let l = LCD.with(|l| {
        l.light = on;
        *l
    });
    if l.state != State::Off && (l.drawn || !on) {
        light(on)
    }
}

// ------------------------------------------------------------------ the controller and the compositor

/// The scaler's coefficients for a picture sent at its own size: stock 0x0206ad54.
const COEFFICIENTS: [[u32; 8]; 5] = [
    [0x4000_0000, 0, 0x4000_0000, 0, 0x4000_0000, 0, 0x4000_0000, 0],
    [0x4000_0000, 0, 0x4000_0000, 0, 0x4000_0000, 0, 0x4000_0000, 0],
    [0x4000, 0xff08_3efb, 0xfc12_3af8, 0xfa1e_31f7, 0xf827_29f8, 0xf731_1efa, 0xf83a_12fc, 0xfb3e_08ff],
    [0x4000_0000, 0, 0x4000_0000, 0, 0x4000_0000, 0, 0x4000_0000, 0],
    [0x4000_0000, 0, 0x4000_0000, 0, 0x4000_0000, 0, 0x4000_0000, 0],
];

fn engines_off() {
    fixed::write::<0xa800>(0);
    fixed::write::<0xc800>(0);
    fixed::write::<0xc818>(0);
    fixed::write::<0xc828>(0);
    fixed::write::<0xc830>(0);
    spr::clear(0x4800, 1 << 4 | 1 << 21); // their interrupts
}
/// Pins of bank `group` for the LCD controller, input or output (stock 0x020309f8).
fn pins(group: u32, mask: u32, input: bool) {
    spr::set(0x8380 + 4 * group, mask);
    spr::update(0x8040 + 4 * group, mask, if input { mask } else { 0 });
    spr::set(0x8100 + 4 * group, mask);
}
fn set_up() {
    spr::update(0x8348, 0x3c0, 13 << 6);
    pins(2, 0x1fe0, false); // PC5..12, the data
    pins(4, 0x16, false); // PE1, PE2, PE4
    pins(4, 8, true); // PE3, the TE line
    // stock 0x0203038c and what follows 0x02034c40
    fixed::write::<0xa804>(0x0080_9f00);
    fixed::write::<0xa808>(6);
    fixed::write::<0xa80c>(0x44);
    fixed::write::<0xa810>(0x0900_00ff);
    fixed::write::<0x887c>((11 - 1) << 2); // the bus clock's divider, from the panel's record
    for register in (0xa814..=0xa838).step_by(4).chain([0xa860, 0xa864]) {
        spr::write(register, 0);
    }
    // stock 0x0202e334 and what follows 0x02034b80
    fixed::write::<0xc804>(15);
    fixed::write::<0xc808>(0);
    fixed::write::<0xc80c>(0);
    fixed::write::<0xc814>(0); // a colour: black
    fixed::write::<0xc81c>(0x707);
    fixed::write::<0xc824>(0); // the picture's place
    fixed::write::<0xc838>(0x4000);
    for register in (0xc83c..=0xc878).step_by(4) {
        spr::write(register, 0); // no overlays
    }
    for (register, &value) in (0xc880..).step_by(4).zip(COEFFICIENTS.as_flattened()) {
        spr::write(register, value);
    }
    fixed::write::<0xa800>(0x11);
}

/// The end of the program leaves the light and the last picture on: for whoever comes next to put something else there at once.
pub fn stay_lit() {
    STAY_LIT.set(true);
}
/// Whoever ran before has left the panel as [`start`] sets it up, showing a picture, its light on: the next [`start`] keeps that picture until the
/// program's first, and takes no time.
pub fn already_up() {
    ALREADY_UP.set(true);
}

/// Whoever ran before has measured the panel's period, in ticks: the next [`set_te_sync`] only waits for one event.
pub fn period_known(ticks: u32) {
    KNOWN_PERIOD.set(Some(ticks));
}

/// For a program that cannot stop for [`set_te_sync`]'s measure and began with a rough [`period_known`]: the next picture of
/// [`send_untorn`] or [`send_colours_untorn`] waits for an event, whatever the time (a refresh at most), and the period is worked out from that event
/// and the one before. To be called 2 to 12 periods after [`set_te_sync`].
pub fn measure_on_the_way() {
    MEASURE.set(true);
}
/// `first`: the event before.
fn refine_period(first: u32) {
    LCD.with(|l| {
        let (apart, rough) = (l.te.at.wrapping_sub(first), l.te.period_ticks);
        if rough != 0 && apart > rough / 2 && apart < rough * 13 {
            let periods = (apart + rough / 2) / rough;
            l.te.period_ticks = (apart + periods / 2) / periods;
        }
    });
}

/// Milliseconds: the reset line high, low, high again, then after "out of sleep" and after "on".
struct Waits([u32; 3], u32, u32);
/// Seen to do on the camera; stock 0x02002bac has 10, 10, 50, 200, 50 for the reset.
const LONG: Waits = Waits([50, 100, 50], 200, 10);
/// What the NV3030B's datasheet asks for: low 3 ms (8.5.1), 120 from there to "out of sleep" (8.12, note 7), then 5 to the next command (7.1.11).
/// Seen to do on the camera, on a panel that was on before.
const SHORT: Waits = Waits([0, 5, 120], 5, 0);

/// Starts the panel, dark until the first picture: about half a second, with everything served meanwhile. Also after [`State::Error`].
pub fn start() -> bool {
    start_with(&LONG)
}
/// The same in 0.13 s, with the shortest waits of the panel's datasheet.
pub fn start_quickly() -> bool {
    start_with(&SHORT)
}
fn start_with(&Waits([high, low, released], awake, on): &Waits) -> bool {
    let up = ALREADY_UP.get();
    ALREADY_UP.set(false); // once: after an error it is a whole start
    LCD.with(|l| {
        l.state = State::Initializing;
        l.running = None;
        l.drawn = up;
        l.light = true;
        l.te.enabled = false;
    });
    service::on_poll(poll);
    service::on_stop(stop);
    engines_off(); // whoever was here before may have left a transfer running
    spr::clear(0x8840, 1 << 25 | 1 << 7);
    if up {
        set_up();
        LCD.with(|l| l.state = State::Ready);
        return true;
    }
    light(false);
    reset_line(true);
    time::delay_ms(high);
    set_up();
    reset_line(false);
    time::delay_ms(low);
    reset_line(true);
    time::delay_ms(released);
    for &(code, data) in PANEL {
        if !command(code, data) {
            fail();
            return false;
        }
        match code {
            0x11 => time::delay_ms(awake),
            0x29 => time::delay_ms(on),
            _ => {}
        }
    }
    LCD.with(|l| l.state = State::Ready);
    true
}

/// Screen dark, controller and compositor off, once the picture being sent is done.
pub fn stop() {
    if state() == State::Off {
        return;
    }
    let end = Deadline::after_ms(100);
    while state() == State::Busy && !end.passed() {
        poll()
    }
    off(State::Off);
}
fn off(state: State) {
    starter::remove();
    if !STAY_LIT.get() {
        light(false);
    }
    engines_off();
    spr::clear(0xa804, 0x001f_0000);
    fixed::write::<0xa85c>(0);
    fixed::write::<0xa86c>(0);
    LCD.with(|l| {
        l.running = None;
        l.state = state
    });
}
fn fail() {
    LCD.with(|l| l.timeouts += 1);
    off(State::Error);
}

// ------------------------------------------------------------------ pictures

/// Sends an NV21 picture (chroma: V first) to the place `x`, `y` of the screen in the current [`Order`], from the next TE event if
/// [`set_te_sync`] is on, which it then waits for. The rest of the transfer goes on by itself, some 12 ms for the whole screen, while the state is
/// [`State::Busy`]. False, and nothing done, unless it is [`State::Ready`]. Width and height are even; `pitch`, the bytes from a line to
/// the next in both planes, and the planes' addresses are multiples of 32.
///
/// # Safety
/// `luma` (`pitch * height` bytes) and `chroma` (half as many) stay as they are until the state is no longer [`State::Busy`].
pub unsafe fn send(x: u32, y: u32, width: u32, height: u32, luma: *const u8, chroma: *const u8, pitch: u32) -> bool {
    unsafe { transfer(None, x, y, width, height, Source::Nv21 { luma, chroma, pitch }) }
}
/// What a picture is made of.
#[derive(Clone, Copy)]
enum Source<'a> {
    Nv21 { luma: *const u8, chroma: *const u8, pitch: u32 },
    /// [`send_colours_untorn`].
    Colours { data: *const u8, palette: &'a [u32; 256] },
}
/// `wait`: it starts by itself after so many ticks.
///
/// # Safety
/// As [`send`].
unsafe fn transfer(wait: Option<u32>, x: u32, y: u32, width: u32, height: u32, source: Source) -> bool {
    let l = LCD.get();
    let (across, down) = l.order.size();
    let in_ram = |plane: u32, bytes: u32| plane % 32 == 0 && (cache::RAM..cache::RAM_END).contains(&plane) && bytes <= cache::RAM_END - plane;
    if l.state != State::Ready
        || width == 0
        || height == 0
        || (width | height) & 1 != 0
        || x >= across
        || y >= down
        || width > across - x
        || height > down - y
        || !match source {
            Source::Nv21 { luma, chroma, pitch } => {
                pitch >= width && pitch % 32 == 0 && pitch <= 4096 && in_ram(luma as u32, pitch * height) && in_ram(chroma as u32, pitch * height / 2)
            }
            Source::Colours { data, .. } => width % 4 == 0 && in_ram(data as u32, width * height)
        }
    {
        return false;
    }
    LCD.with(|l| {
        l.state = State::Busy;
        (l.running, l.from) = (None, None);
        l.started = time::ticks();
    });
    let range = |from: u32, length: u32| {
        let to = from + length - 1;
        [(from >> 8) as u8, from as u8, (to >> 8) as u8, to as u8]
    };
    if !(command(0x36, &[l.order.madctl()]) && command(0x2a, &range(x, width)) && command(0x2b, &range(y, height)) && command(0x2c, &[])) {
        fail();
        return false;
    }
    fixed::set::<0x8010>(4); // data from here on
    settle();
    let size = (height - 1) << 16 | (width - 1);
    fixed::write::<0xa800>(0);
    fixed::write::<0xc800>(0);
    fixed::write::<0xa804>(0x0080_9f00);
    fixed::write::<0xc80c>(0);
    fixed::write::<0xc810>(size);
    fixed::write::<0xc820>(size);
    // RGB565 out, from YUV, the scaler; and the main picture alone, or overlay 0 alone.
    let parts = match source {
        Source::Nv21 { luma, chroma, pitch } => {
            cache::clean(luma as u32, (pitch * height) as usize);
            cache::clean(chroma as u32, (pitch * height / 2) as usize);
            fixed::write::<0xc828>(luma as u32);
            fixed::write::<0xc830>(chroma as u32);
            fixed::write::<0xc82c>(pitch / 4);
            fixed::write::<0xc834>(pitch / 4);
            0x52081
        }
        Source::Colours { data, palette } => {
            cache::clean(data as u32, (width * height) as usize);
            for (i, &word) in palette.iter().enumerate() {
                // SAFETY: overlay 0's palette memory, which nothing reads now; written by words as the stock firmware does.
                unsafe { (0x50000 as *mut u32).add(i).write_volatile(word) };
            }
            fixed::write::<0xc83c>(size);
            fixed::write::<0xc840>(0); // its place in what goes out
            fixed::write::<0xc844>(data as u32);
            fixed::write::<0xc848>(((width * height + 7) & !7) - 1);
            0x52082
        }
    };
    // The scaler, one to one: without it the rows come out scrambled.
    fixed::write::<0xc920>(1 << 16);
    fixed::write::<0xc924>(1 << 16);
    fixed::write::<0xc928>(size);
    fixed::write::<0xc92c>(size);
    fixed::write::<0xc818>(parts);
    fixed::write::<0xa840>(width);
    fixed::write::<0xa844>(height);
    fixed::write::<0xa848>(width - 1);
    fixed::write::<0xa84c>(height - 1);
    fixed::write::<0xa854>(width * height * 2 - 1);
    fixed::write::<0xa85c>(PACKING);
    fixed::write::<0xa868>(0);
    fixed::write::<0xa86c>(0);
    if let Some(wait) = wait {
        starter::arm(wait)
    } else if l.te.enabled {
        trigger_at_te()
    } else {
        trigger()
    }
    LCD.with(|l| {
        l.from = wait.map(|w| time::ticks().wrapping_add(w));
        l.running = Some(Deadline::after_ms(1000));
        l.transfers += 1;
    });
    true
}

/// [`send`] for a picture in the [`Order::Panel`], without a tear and mostly without a wait. The panel shows its lines in 19 ms and a picture is written
/// in 12, so one begun early in a refresh overtakes it, which shows as a tear; one begun later stays behind it to the end, and ahead of the next. So this
/// goes at once but in the first 7 ms of a refresh: then it is set up, and a timer's interrupt starts it when they have passed, whatever the program does. When the refreshes are is known from the last event seen; one is waited
/// for when it is due within 2 ms, or none was seen for a second. Without a period ([`set_te_sync`] measures it) it is [`send`].
///
/// # Safety
/// As [`send`].
pub unsafe fn send_untorn(x: u32, y: u32, width: u32, height: u32, luma: *const u8, chroma: *const u8, pitch: u32) -> bool {
    unsafe { untorn(x, y, width, height, Source::Nv21 { luma, chroma, pitch }) }
}

/// [`send_untorn`] for a picture of colour numbers, one byte a pixel, its lines (`width` bytes, a multiple of 4) one after the other without a gap.
/// `palette`: [`colour`] of each, copied before the picture starts. **No fourth byte of a line (3, 7, 11..) may be 255**: it would start a run of
/// equal pixels, the compositor's own packing.
///
/// # Safety
/// `data` (`width * height` bytes, aligned to 32) stays as it is until the state is no longer [`State::Busy`].
pub unsafe fn send_colours_untorn(x: u32, y: u32, width: u32, height: u32, data: *const u8, palette: &[u32; 256]) -> bool {
    unsafe { untorn(x, y, width, height, Source::Colours { data, palette }) }
}
/// A word of the palette of [`send_colours_untorn`]: RGB565, opaque.
pub const fn colour(r: u8, g: u8, b: u8) -> u32 {
    const fn to(v: u8, most: u32) -> u32 {
        (v as u32 * most + 127) / 255
    }
    31 << 16 | to(r, 31) << 11 | to(g, 63) << 5 | to(b, 31)
}

unsafe fn untorn(x: u32, y: u32, width: u32, height: u32, source: Source) -> bool {
    /// A whole picture's 12.1 ms (measured, docs/hardware/camera/screen.md), and 0.7 more for what the period and the event are off.
    const WHOLE: u32 = 397;
    const MARGIN: u32 = 24;
    const SOON: u32 = 66;
    if state() != State::Ready {
        return false;
    }
    let TeInfo { period_ticks: period, at, enabled, .. } = te_info();
    let since = || time::ticks().wrapping_sub(at);
    let measure = period != 0 && MEASURE.get();
    MEASURE.set(false);
    let at_event = measure || period != 0 && (since() > 32768 || since() % period + SOON >= period);
    let from = (period + MARGIN).saturating_sub(WHOLE * width * height / (PANEL_WIDTH * PANEL_HEIGHT));
    let phase = if period == 0 { 0 } else { since() % period };
    let wait = (period != 0 && !at_event && phase < from).then(|| from - phase);
    LCD.with(|l| l.te.enabled = at_event);
    let sent = unsafe { transfer(wait, x, y, width, height, source) };
    LCD.with(|l| l.te.enabled = enabled && l.te_misses < 3); // as set_te_sync left it
    if measure && sent && te_info().at != at {
        refine_period(at);
    }
    sent
}

fn trigger() {
    fixed::write::<0xa800>(0x11);
    fixed::write::<0xc800>(3);
    fixed::write::<0xa800>(0x13);
}

/// Timer 2 ends once, and its interrupt does what [`trigger`] does: the only interrupt of our programs. Everything else is polled. The panel is
/// refreshed every 19 ms and a picture must start at the right moment of that, while a game may draw for 40 without calling any driver.
mod starter {
    use super::*;
    const SLOT: *mut u32 = core::ptr::without_provenance_mut(0x50);
    const LINE: u32 = 1 << 2;
    const RUN: u32 = 0x3809; // the CPU's clock / 128
    const PER_SECOND: u32 = 144_000_000 / 128;
    /// What was in the vector and in the status register.
    static BEFORE: Global<Option<([u32; 4], u32)>> = Global::new(None);

    // The vector's hardware keeps no register and writes nothing to the stack; below r1 a function may use 128 bytes. r3 is saved in the vector.
    core::arch::global_asm!(
        ".nodelay",
        ".section .text.lcd_starter, \"ax\"",
        ".global lcd_starter",
        ".type lcd_starter, @function",
        "lcd_starter:",
        "l.sw -204(r1), r4",
        "l.ori r3, r0, 0xa800",
        "l.ori r4, r0, 0x11",
        "l.mtspr r3, r4, 0",
        "l.ori r3, r0, 0xc800",
        "l.ori r4, r0, 3",
        "l.mtspr r3, r4, 0",
        "l.ori r3, r0, 0xa800",
        "l.ori r4, r0, 0x13",
        "l.mtspr r3, r4, 0",
        // the timer off, its interrupt acknowledged
        "l.ori r3, r0, 0x9820",
        "l.mtspr r3, r0, 0",
        "l.ori r3, r0, 0x98b0",
        "l.ori r4, r0, 0x20",
        "l.mtspr r3, r4, 0",
        "l.lwz r4, -204(r1)",
        "l.lwz r3, -200(r1)",
        "l.rfe",
        "l.nop",
    );
    unsafe extern "C" {
        fn lcd_starter();
    }

    pub fn arm(ticks: u32) {
        if BEFORE.get().is_none() {
            let handler = lcd_starter as *const () as u32;
            // l.sw -200(r1),r3; l.movhi r3,hi; l.ori r3,r3,lo; l.jr r3
            let code = [0xd7e1_1f38, 0x1860_0000 | handler >> 16, 0xa863_0000 | handler & 0xffff, 0x4400_1800];
            let mut old = [0; 4];
            for i in 0..4 {
                // SAFETY: the vector is on-chip RAM and nobody else's; interrupts are off.
                unsafe {
                    old[i] = SLOT.add(i).read_volatile();
                    SLOT.add(i).write_volatile(code[i]);
                }
            }
            cache::invalidate_code();
            BEFORE.set(Some((old, spr::read(0x18) & 0x4006)));
            spr::write(0x50, 0); // the vectors' base
            spr::set(0x18, 0x4000); // which counts, not the BootROM's
            spr::clear(0x8840, 1 << 12); // the timer's clock
            spr::clear(0x4804, LINE);
        }
        spr::write(0x4800, LINE); // the only one ever let through
        spr::set(0x18, 2);
        fixed::write::<0x9820>(0);
        fixed::write::<0x98b0>(0x20);
        fixed::write::<0x9824>(0);
        fixed::write::<0x9828>((ticks.min(1000) * PER_SECOND >> 15).max(1));
        fixed::write::<0x9820>(RUN);
    }
    /// True if it had not ended yet.
    pub fn disarm() -> bool {
        spr::clear(0x18, 2);
        let armed = fixed::read::<0x9820>() & 1 != 0;
        fixed::write::<0x9820>(0);
        fixed::write::<0x98b0>(0x20);
        armed
    }
    /// As it was before the first [`arm`].
    pub fn remove() {
        let Some((old, status)) = BEFORE.get() else { return };
        disarm();
        spr::clear(0x4800, LINE);
        spr::update(0x18, 0x4006, status & 0x4000);
        for (i, word) in old.into_iter().enumerate() {
            // SAFETY: as in `arm`.
            unsafe { SLOT.add(i).write_volatile(word) };
        }
        cache::invalidate_code();
        BEFORE.set(None);
    }
}

/// Ends the transfer when both engines are done. Called by [`service::poll`].
pub fn poll() {
    let l = LCD.get();
    let Some(deadline) = l.running else { return };
    // A millisecond late: the program has had the interrupts off.
    if l.from.is_some_and(|from| (time::ticks().wrapping_sub(from) as i32) > 33) {
        LCD.with(|l| l.from = None);
        if starter::disarm() {
            trigger()
        }
    }
    if fixed::read::<0xa804>() & 0x8000_0008 != 0x8000_0008 || fixed::read::<0xc80c>() & 1 == 0 {
        if deadline.passed() {
            fail()
        }
        return;
    }
    fixed::write::<0xc800>(0);
    fixed::write::<0xc818>(0);
    fixed::write::<0xc828>(0);
    fixed::write::<0xc830>(0);
    fixed::write::<0xc80c>(0);
    fixed::write::<0xa804>(0x0080_0800);
    if fixed::read::<0xa800>() & 0x20 != 0 {
        fixed::write::<0xa800>(0x11); // the next commands go out without waiting for the TE event
    }
    LCD.with(|l| {
        l.running = None;
        l.state = State::Ready;
        l.last_transfer = time::ticks().wrapping_sub(l.started);
        l.drawn = true;
    });
    if !l.drawn && l.light {
        light(true)
    }
}

// ------------------------------------------------------------------ the TE line
// Event 4 of the controller: 0xa804 bit 4, acknowledged by bit 12, enabled by bit 20, with 0xa800 bit 5 (stock 0x02034d68..0x02034d94). Its
// handler 0x02033a60 sets 0xa800 bit 1, the trigger. On this camera one comes every 624 ticks (measured).

/// Waits for the next event; its time, or none within 40 ms.
fn te_event() -> Option<u32> {
    let end = Deadline::after_ms(40);
    fixed::write::<0xa804>(0x0090_1000);
    for i in 1u32.. {
        if fixed::read::<0xa804>() & 0x10 != 0 {
            return Some(time::ticks());
        }
        if i % 256 == 0 {
            if end.passed() {
                break;
            }
            service::poll();
        }
    }
    None
}
fn trigger_at_te() {
    let from = time::ticks();
    fixed::write::<0xa800>(0x31);
    fixed::write::<0xc800>(3);
    let event = te_event();
    fixed::write::<0xa800>(if event.is_some() { 0x33 } else { 0x11 });
    if event.is_none() {
        fixed::write::<0xa800>(0x13);
    }
    LCD.with(|l| match event {
        Some(at) => {
            l.te.synced += 1;
            l.te.at = at;
            l.te_misses = 0;
            l.te.last_wait_ticks = at.wrapping_sub(from);
            l.te.max_wait_ticks = l.te.max_wait_ticks.max(l.te.last_wait_ticks);
        }
        None => {
            l.te.timeouts += 1;
            l.te_misses += 1;
            l.te.enabled = l.te_misses < 3;
        }
    });
}
/// Whether pictures are sent from the TE event. Switching it on measures the period, which takes about five refreshes, and
/// is refused (false) unless the state is [`State::Ready`].
pub fn set_te_sync(on: bool) -> bool {
    if !on {
        LCD.with(|l| l.te.enabled = false);
        return true;
    }
    if state() != State::Ready {
        return false;
    }
    fixed::write::<0xa800>(0x31);
    let period = te_event().and_then(|first| {
        if let Some(known) = KNOWN_PERIOD.get() {
            return Some((known, first));
        }
        let mut last = first;
        for _ in 0..4 {
            service::waiting(); // the speaker: this takes 60 ms and more
            last = te_event()?;
        }
        Some((last.wrapping_sub(first) / 4, last))
    });
    fixed::write::<0xa804>(0x0080_1000);
    fixed::write::<0xa800>(0x11);
    LCD.with(|l| {
        (l.te.period_ticks, l.te.at) = period.unwrap_or((0, 0));
        l.te_misses = 0;
        l.te.enabled = true;
    });
    KNOWN_PERIOD.set(None); // once: a panel started anew is measured
    true
}
