//! The screen: an NV3030B panel of 240 x 320 on the LCD controller's 8-bit bus (SPRs 0xa800.., clock gate 0x8840 bit 25), fed with NV21 pictures
//! by the compositor (0xc800.., gate bit 7), which reads them from RAM and turns them into RGB565. The stock firmware's set-up is at 0x02034b0c;
//! it sends a frame at each tearing-effect event from its interrupts, here the same events are polled.
use crate::{cache, global::Global, pm, println, service, spr, spr::fixed, time, time::Deadline};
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
    Panel,
    /// 320 x 240, as the camera is held: from the top left, rows to the right. Sent by [`send`] the panel turns it, and it can show a tear;
    /// by [`send_turning`] the compositor does, and it does not.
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

/// The tearing-effect line (PE3). Times in ticks of 1/32768 s.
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
static ALREADY_UP: Global<bool> = Global::new(false);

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
/// How long the last picture took, the wait for the tearing-effect event included.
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

/// The stock table (flash 0x7e884): command, data, milliseconds to wait. One entry differs, see the end.
const PANEL: &[(u8, &[u8], u32)] = &[
    (0xfd, &[0x06, 0x08], 0),
    (0x61, &[0x07, 0x04], 0),
    (0x62, &[0x00, 0x04, 0x40], 0),
    (0x65, &[0x08, 0x10, 0x21], 0),
    (0x66, &[0x08, 0x10, 0x21], 0),
    (0x67, &[0x21, 0x40], 0),
    (0x68, &[0x9f, 0x30, 0x2a, 0x21], 0),
    (0xb1, &[0x0f, 0x02, 0x04], 0),
    (0xb4, &[0x01], 0),
    (0xb5, &[0x02, 0x02, 0x0a, 0x14], 0),
    (0xb6, &[0x44, 0x00, 0x9f, 0x00, 0x02], 0),
    (0xe6, &[0x00, 0xff], 0),
    (0xe7, &[0x01, 0x04, 0x03, 0x03, 0x00, 0x12], 0),
    (0xe8, &[0x00, 0x50, 0x00], 0),
    (0xec, &[0x52], 0),
    (0xdf, &[0x11], 0),
    (0xe0, &[0x04, 0x05, 0x0c, 0x0f, 0x0e, 0x10, 0x0f, 0x16], 0),
    (0xe3, &[0x16, 0x10, 0x10, 0x0d, 0x0e, 0x09, 0x04, 0x05], 0),
    (0xe1, &[0x2f, 0x76], 0),
    (0xe4, &[0x75, 0x2f], 0),
    (0xe2, &[0x26, 0x1f, 0x23, 0x36, 0x38, 0x3f], 0),
    (0xe5, &[0x3f, 0x3a, 0x36, 0x20, 0x27, 0x26], 0),
    (0xf6, &[0x01, 0x30], 0),
    (0xf1, &[0x01, 0x01, 0x02], 0),
    (0xfd, &[0xfa, 0xfc], 0),
    (0x3a, &[0x55], 0), // RGB565
    (0x35, &[0x00], 0), // the tearing-effect output on
    (0x36, &[0x00], 0),
    (0x11, &[], 200), // out of sleep
    // Stock: 0x21, inversion on, with bit 31 of PACKING. With 0x20 and that bit clear the colours are true (seen on the camera).
    (0x20, &[], 0),
    (0x29, &[], 10), // on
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
/// The reset line is an output of the SoC's own (stock 0x0202be60, selector 2).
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
    if pm::update(0x54, 0x40, if on { 0x40 } else { 0 }).is_none() {
        println!("lcd: the power chip does not answer");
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

/// In 0xc818: the compositor's order 4 (bits 8 to 10; docs/hardware/soc/display.md).
const QUARTER_LEFT: u32 = 4 << 8;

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
    pins(4, 8, true); // PE3, the tearing effect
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

/// Starts the panel, dark until the first picture: about half a second, with everything served meanwhile. Also after [`State::Error`].
pub fn start() -> bool {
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
    // The times of the reset: 50, 100, 50 ms, seen to do; stock 0x02002bac has 10, 10, 50, 200, 50.
    reset_line(true);
    time::delay_ms(50);
    set_up();
    reset_line(false);
    time::delay_ms(100);
    reset_line(true);
    time::delay_ms(50);
    for &(code, data, wait) in PANEL {
        if !command(code, data) {
            fail();
            return false;
        }
        if wait > 0 {
            time::delay_ms(wait)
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

/// Sends an NV21 picture (chroma: V first) to the place `x`, `y` of the screen in the current [`Order`], from the next tearing-effect event if
/// [`set_te_sync`] is on, which it then waits for. The rest of the transfer goes on by itself, some 20 ms for the whole screen, while the state is
/// [`State::Busy`]. False, and nothing done, unless it is [`State::Ready`]. Width and height are even; `pitch`, the bytes from a line to
/// the next in both planes, and the planes' addresses are multiples of 32.
///
/// # Safety
/// `luma` (`pitch * height` bytes) and `chroma` (half as many) stay as they are until the state is no longer [`State::Busy`].
pub unsafe fn send(x: u32, y: u32, width: u32, height: u32, luma: *const u8, chroma: *const u8, pitch: u32) -> bool {
    unsafe { transfer(LCD.get().order, false, x, y, width, height, luma, chroma, pitch) }
}
/// `turn`: the picture is [`Order::Landscape`] in memory, and the compositor turns it into the panel's order as it sends it.
///
/// # Safety
/// As [`send`].
#[allow(clippy::too_many_arguments)]
unsafe fn transfer(order: Order, turn: bool, x: u32, y: u32, width: u32, height: u32, luma: *const u8, chroma: *const u8, pitch: u32) -> bool {
    let l = LCD.get();
    let (across, down) = order.size();
    let in_ram = |plane: u32, lines: u32| plane % 32 == 0 && (cache::RAM..cache::RAM_END).contains(&plane) && pitch * lines <= cache::RAM_END - plane;
    if l.state != State::Ready
        || width == 0
        || height == 0
        || (width | height) & 1 != 0
        || x >= across
        || y >= down
        || width > across - x
        || height > down - y
        || pitch < width
        || pitch % 32 != 0
        || pitch > 4096
        || !in_ram(luma as u32, height)
        || !in_ram(chroma as u32, height / 2)
    {
        return false;
    }
    LCD.with(|l| {
        l.state = State::Busy;
        l.running = None;
        l.started = time::ticks();
    });
    let range = |from: u32, length: u32| {
        let to = from + length - 1;
        [(from >> 8) as u8, from as u8, (to >> 8) as u8, to as u8]
    };
    // What the panel gets: turned, the picture's columns from the right one, each from the top.
    let (panel, px, py, w, h) = if turn { (Order::Panel, y, PANEL_HEIGHT - x - width, height, width) } else { (order, x, y, width, height) };
    if !(command(0x36, &[panel.madctl()]) && command(0x2a, &range(px, w)) && command(0x2b, &range(py, h)) && command(0x2c, &[])) {
        fail();
        return false;
    }
    fixed::set::<0x8010>(4); // data from here on
    settle();
    cache::clean(luma as u32, (pitch * height) as usize);
    cache::clean(chroma as u32, (pitch * height / 2) as usize);
    let (size, sent) = ((height - 1) << 16 | (width - 1), (h - 1) << 16 | (w - 1));
    let first = if turn { width - 1 } else { 0 }; // the pixel sent first
    fixed::write::<0xa800>(0);
    fixed::write::<0xc800>(0);
    fixed::write::<0xa804>(0x0080_9f00);
    fixed::write::<0xc80c>(0);
    fixed::write::<0xc810>(sent);
    fixed::write::<0xc820>(size); // as in memory
    fixed::write::<0xc828>(luma as u32 + first);
    fixed::write::<0xc830>(chroma as u32 + first);
    fixed::write::<0xc82c>(pitch / 4);
    fixed::write::<0xc834>(pitch / 4);
    // The scaler, one to one: without it the rows come out scrambled.
    fixed::write::<0xc920>(1 << 16);
    fixed::write::<0xc924>(1 << 16);
    fixed::write::<0xc928>(sent);
    fixed::write::<0xc92c>(sent);
    fixed::write::<0xc818>(0x52081 | if turn { QUARTER_LEFT } else { 0 }); // RGB565 out, from YUV, the scaler, the main picture alone
    fixed::write::<0xa840>(w);
    fixed::write::<0xa844>(h);
    fixed::write::<0xa848>(w - 1);
    fixed::write::<0xa84c>(h - 1);
    fixed::write::<0xa854>(width * height * 2 - 1);
    fixed::write::<0xa85c>(PACKING);
    fixed::write::<0xa868>(0);
    fixed::write::<0xa86c>(0);
    if l.te.enabled {
        trigger_at_te()
    } else {
        fixed::write::<0xa800>(0x11);
        fixed::write::<0xc800>(3);
        fixed::write::<0xa800>(0x13);
    }
    LCD.with(|l| {
        l.running = Some(Deadline::after_ms(1000));
        l.transfers += 1;
    });
    true
}

/// [`send`] for a picture in the [`Order::Panel`], without a tear and mostly without a wait. The panel shows its lines in 19 ms and a picture is written
/// in 12, so one begun early in a refresh overtakes it, which shows as a tear; one begun later stays behind it to the end, and ahead of the next. So this
/// goes at once but in the first 7 ms of a refresh, and waits for them to pass. When the refreshes are is known from the last event seen; one is waited
/// for when it is due within 2 ms, or none was seen for a second. Without a period ([`set_te_sync`] measures it) it is [`send`].
///
/// # Safety
/// As [`send`].
pub unsafe fn send_untorn(x: u32, y: u32, width: u32, height: u32, luma: *const u8, chroma: *const u8, pitch: u32) -> bool {
    unsafe { untorn(LCD.get().order, false, x, y, width, height, luma, chroma, pitch) }
}
/// [`send_untorn`] for a picture that is [`Order::Landscape`] in memory, whatever the current order: the compositor turns it on the way, in the same time.
///
/// # Safety
/// As [`send`].
pub unsafe fn send_turning(x: u32, y: u32, width: u32, height: u32, luma: *const u8, chroma: *const u8, pitch: u32) -> bool {
    unsafe { untorn(Order::Landscape, true, x, y, width, height, luma, chroma, pitch) }
}
/// # Safety
/// As [`send`].
#[allow(clippy::too_many_arguments)]
unsafe fn untorn(order: Order, turn: bool, x: u32, y: u32, width: u32, height: u32, luma: *const u8, chroma: *const u8, pitch: u32) -> bool {
    /// A whole picture's 12.1 ms (measured, docs/hardware/camera/screen.md), and 0.7 more for what the period and the event are off.
    const WHOLE: u32 = 397;
    const MARGIN: u32 = 24;
    const SOON: u32 = 66;
    if state() != State::Ready {
        return false;
    }
    let TeInfo { period_ticks: period, at, enabled, .. } = te_info();
    let since = || time::ticks().wrapping_sub(at);
    let at_event = period != 0 && (since() > 32768 || since() % period + SOON >= period);
    if period != 0 && !at_event {
        let from = (period + MARGIN).saturating_sub(WHOLE * width * height / (PANEL_WIDTH * PANEL_HEIGHT));
        while since() % period < from {
            service::poll();
        }
    }
    LCD.with(|l| l.te.enabled = at_event);
    let sent = unsafe { transfer(order, turn, x, y, width, height, luma, chroma, pitch) };
    LCD.with(|l| l.te.enabled = enabled && l.te_misses < 3); // as set_te_sync left it
    sent
}

/// Ends the transfer when both engines are done. Called by [`service::poll`].
pub fn poll() {
    let l = LCD.get();
    let Some(deadline) = l.running else { return };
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
        fixed::write::<0xa800>(0x11); // the next commands go out without waiting for the tearing effect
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

// ------------------------------------------------------------------ the tearing effect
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
/// Whether pictures are sent from the tearing-effect event. Switching it on measures the period, which takes about five refreshes, and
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
    true
}
