//! The debug link: what `tools/` asks of a running program. A request is a header of 24 bytes, little endian, and data:
//!
//! `"APXD"`, version 1, operation, space, width (bit 7: raw), sequence number (4), address (4), length (4), status (4)
//!
//! The answer has the same header, with the length of its data and a status. Two ways in:
//! - [`LINK`], the function a program is on the bus unless it chooses another: 1908:3319, bulk endpoint 1 both ways;
//! - with any function, vendor requests on endpoint 0, which a computer can send to a disk it has mounted: `0x40, 0xa0` gives the request,
//!   `0xc0, 0xa0` fetches the answer.
//!
//! Operation 16 calls a routine in the middle of the main loop, for looking at the chip without a program of one's own: six values (r3 to r8), then,
//! if the address is 0, the routine itself, which runs where it was received (it must not depend on its address). The answer is what it leaves in
//! r11. It is an ordinary function: it keeps r1, r2, r9, r10 and the even registers from r14, and must not serve the drivers. The watchdog runs.
//! On endpoint 0 a request is 512 bytes at most, so a routine 464.
//!
//! What ends the program (loader, restart, power off) is done by the program's main loop, once the answer has gone.
//!
//! The protocol is that of `debug.c` of matu6968's [appotech-sdk](https://github.com/matu6968/appotech-sdk), which this follows: MIT licence, ../../../LICENSE-appotech-sdk.
use super::{Function, core};
use crate::{cache, clock, console, end, exception, global::Global, keys, println, spr, time};
use ::core::fmt::{self, Write};

pub(super) const REQUEST: u8 = 0xa0;
const HEADER: usize = 24;
const MOST: usize = 4096;
const PACKET: usize = 512;

const INVALID: u32 = 1;
const RANGE: u32 = 2;
const UNSUPPORTED: u32 = 3;
const PROTECTED: u32 = 4;

/// A request and then its answer, in the same place; and room for a whole packet too many.
#[repr(align(16))]
struct Buffer([u8; HEADER + MOST + PACKET]);
static BUFFER: Global<Buffer> = Global::new(Buffer([0; HEADER + MOST + PACKET]));

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Receiving { got: usize },
    Sending { sent: usize, length: usize },
}
struct State {
    stage: Stage,
    /// When the request began.
    began: u32,
    /// The answer that waits to be fetched on endpoint 0, and since when.
    kept: Option<(usize, u32)>,
    leave: Option<(Leave, u32)>,
    held: bool,
}
static STATE: Global<State> =
    Global::new(State { stage: Stage::Receiving { got: 0 }, began: 0, kept: None, leave: None, held: false });

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leave {
    /// To the BootROM's loader.
    Loader,
    Restart,
    PowerOff,
}
/// Operation, address, length, and where the answer goes ([`MOST`] bytes); its length, or `None` if it does not know the operation.
pub type Other = fn(u8, u32, u32, &mut [u8]) -> Option<usize>;
static OTHER: Global<Option<Other>> = Global::new(None);
/// `f` answers the operations from 32 up, which bring no data. It must not serve the drivers.
pub fn on_other(f: Other) {
    OTHER.set(Some(f))
}

/// Ends the program soon: from the main loop, when the answer has gone and nothing holds it.
pub fn leave(how: Leave) {
    STATE.with(|s| s.leave = Some((how, time::ticks())))
}
/// Whether the program is to end soon: in the middle of a film, it finishes it now.
pub fn leaving() -> bool {
    STATE.with(|s| s.leave.is_some())
}
/// While true, a request to leave waits (5 s at most): the program is writing a file.
pub fn hold(on: bool) {
    STATE.with(|s| s.held = on)
}

pub(super) fn leave_if_asked() {
    let Some((how, asked)) = STATE.with(|s| s.leave) else { return };
    let waited = time::ticks().wrapping_sub(asked);
    if waited < time::ms(100) || waited < time::ms(5000) && STATE.with(|s| s.held) || waited < time::ms(500) && sending() {
        return;
    }
    STATE.with(|s| s.leave = None);
    println!("usb: leaving, {how:?}");
    if !super::is(&LINK) {
        // the computer must not take a disk or a camera for the loader
        core::leave_bus();
        time::delay_ms(400);
    }
    match how {
        #[cfg(feature = "rt")]
        Leave::Loader => end::to_loader(),
        #[cfg(not(feature = "rt"))]
        Leave::Loader => end::reboot(),
        Leave::Restart => end::reboot(),
        Leave::PowerOff => end::power_off(),
    }
    println!("usb: the program could not end");
    if !super::is(&LINK) {
        super::start();
    }
}
fn sending() -> bool {
    core::answering() || STATE.with(|s| matches!(s.stage, Stage::Sending { .. }))
}

pub struct Link;
pub static LINK: Link = Link;

const fn configuration(packet: u16) -> [u8; 32] {
    let [low, high] = packet.to_le_bytes();
    [
        9, 2, 32, 0, 1, 1, 0, 0x80, 50, //
        9, 4, 0, 0, 2, 0xff, 0, 1, 0, //
        7, 5, 0x01, 2, low, high, 0, //
        7, 5, 0x81, 2, low, high, 0,
    ]
}
static CONFIGURATIONS: [[u8; 32]; 2] = [configuration(64), configuration(512)];

impl Function for Link {
    fn device(&self) -> &[u8; 18] {
        &[18, 1, 0, 2, 0, 0, 0, 64, 0x08, 0x19, 0x19, 0x33, 0, 1, 1, 2, 0, 1]
    }
    fn configuration(&self, high_speed: bool) -> &[u8] {
        &CONFIGURATIONS[high_speed as usize]
    }
    fn string(&self, index: u8) -> Option<&str> {
        match index {
            1 => Some("AppoTech SDK"),
            2 => Some("JT5295 SDK Debug"),
            _ => None,
        }
    }
    fn configured(&self, _on: bool) {
        STATE.with(|s| s.stage = Stage::Receiving { got: 0 })
    }
    fn interface(&self, _interface: u8, _alternate: u8) {
        self.configured(true)
    }
    fn unstalled(&self, _endpoint: u8) {
        self.configured(true)
    }
    fn poll(&self) {
        match STATE.with(|s| s.stage) {
            Stage::Receiving { got } => receive(got),
            Stage::Sending { sent, length } => send(sent, length),
        }
    }
}

fn receive(mut got: usize) {
    let now = time::ticks();
    // the buffer is endpoint 0's for the time being
    if core::answering() || got == 0 && STATE.with(|s| s.kept.is_some_and(|(_, since)| now.wrapping_sub(since) < time::ms(500))) {
        return;
    }
    if got != 0 && now.wrapping_sub(STATE.with(|s| s.began)) > time::ms(500) {
        got = 0;
    }
    let Some(count) = BUFFER.with(|b| super::receive(0x01, &mut b.0[got..])) else {
        return STATE.with(|s| s.stage = Stage::Receiving { got });
    };
    if got == 0 {
        STATE.with(|s| (s.began, s.kept) = (now, None));
    }
    got += count;
    let stage = BUFFER.with(|b| {
        if got < HEADER {
            return Stage::Receiving { got };
        }
        let length = word(&b.0, 16) as usize;
        let whole = HEADER + if carries_data(b.0[5]) { length } else { 0 };
        if b.0[..4] != *b"APXD" || length > MOST && b.0[5] != 32 || got > whole {
            Stage::Receiving { got: 0 }
        } else if got < whole {
            Stage::Receiving { got }
        } else {
            Stage::Sending { sent: 0, length: answer(&mut b.0, got) }
        }
    });
    STATE.with(|s| s.stage = stage);
}
fn send(mut sent: usize, length: usize) {
    let packet = super::packet_size(0x81);
    while super::can_send(0x81) {
        let end = length.min(sent + packet);
        if !BUFFER.with(|b| super::send(0x81, &b.0[sent..end])) {
            break;
        }
        // a last packet that is full is followed by an empty one
        let last = end - sent < packet;
        sent = end;
        if last {
            return STATE.with(|s| s.stage = Stage::Receiving { got: 0 });
        }
    }
    STATE.with(|s| s.stage = Stage::Sending { sent, length });
}

/// The request on endpoint 0.
pub(super) fn request(data: &[u8]) -> bool {
    if data.len() < HEADER || STATE.with(|s| s.stage != Stage::Receiving { got: 0 }) {
        return false;
    }
    let length = BUFFER.with(|b| {
        b.0[..data.len()].copy_from_slice(data);
        answer(&mut b.0, data.len())
    });
    STATE.with(|s| s.kept = Some((length, time::ticks())));
    true
}
/// Its answer.
pub(super) fn fetch() -> Option<&'static [u8]> {
    let (length, _) = STATE.with(|s| s.kept.take())?;
    // SAFETY: while the core sends it (`core::answering`), nothing here writes the buffer: `receive` waits, and a new request ends the answer.
    Some(unsafe { ::core::slice::from_raw_parts(BUFFER.with(|b| b.0.as_ptr()), length) })
}

fn word(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}
fn carries_data(operation: u8) -> bool {
    !matches!(operation, 0 | 1 | 3 | 4 | 32..)
}

/// Text in a buffer; an error if it does not fit.
struct Text<'a> {
    to: &'a mut [u8],
    used: usize,
}
impl Write for Text<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let end = self.used + s.len();
        self.to.get_mut(self.used..end).ok_or(fmt::Error)?.copy_from_slice(s.as_bytes());
        self.used = end;
        Ok(())
    }
}

/// Does what the request of `got` bytes in `b` asks, and leaves the answer there; its length.
fn answer(b: &mut [u8], got: usize) -> usize {
    let (operation, space, width, raw) = (b[5], b[6], b[7] as u32 & 0x7f, b[7] & 0x80 != 0);
    let (address, length) = (word(b, 12), word(b, 16) as usize);
    let plain = space == 0 && width == 1;
    let good = b[..5] == *b"APXD\x01" && word(b, 20) == 0 && (length <= MOST || operation == 32) && (!raw || operation == 2);
    let has_data = got == HEADER + length;
    let body = &mut b[HEADER..HEADER + MOST];
    let result = match operation {
        _ if !good => Err(INVALID),
        0 | 3 | 4 | 6 | 7 if !plain => Err(INVALID),
        0 | 3 | 4 if address != 0 => Err(INVALID),
        0 if length == 0 => {
            let mut text = Text { to: body, used: 0 };
            info(&mut text).map(|_| text.used).map_err(|_| INVALID)
        }
        1 => access(space, width, address, &mut body[..length], false).map(|_| length),
        2 if !has_data => Err(INVALID),
        2 if !raw && space != 2 && length != 0 && ours(address, length) => Err(PROTECTED),
        2 => access(space, width, address, &mut body[..length], true).map(|_| 0),
        3 if length == 0 => {
            leave(Leave::Loader);
            Ok(0)
        }
        4 => Ok(console::read(&mut body[..length])),
        // the key ladder
        6 if length == 0 && address == 0 => {
            let mut text = Text { to: body, used: 0 };
            let (adc, held) = (keys::info().adc, keys::held());
            write!(text, "{{\"adc\":{adc},\"state\":\"{held:?}\",\"raw_state\":\"{:?}\"}}", keys::Key::from_ladder(adc))
                .map(|_| text.used)
                .map_err(|_| INVALID)
        }
        7 if length == 0 && address == 4 => {
            leave(Leave::Restart);
            Ok(0)
        }
        7 if length == 0 && address == 5 => {
            leave(Leave::PowerOff);
            Ok(0)
        }
        0 | 3 => Err(INVALID),
        16 if space != 0 || width != 4 || raw || !has_data => Err(INVALID),
        16 => call(address, &mut body[..length]),
        // the length of 32 is a time
        32.. => OTHER.get().and_then(|f| f(operation, address, length as u32, body)).ok_or(UNSUPPORTED),
        _ => Err(UNSUPPORTED),
    };
    let (length, status) = match result {
        Ok(length) => (length, 0),
        Err(status) => (0, status),
    };
    b[16..20].copy_from_slice(&(length as u32).to_le_bytes());
    b[20..24].copy_from_slice(&status.to_le_bytes());
    HEADER + length
}

/// Calls the routine at `address`, or the one in `body` after its six values, and puts its result there.
fn call(address: u32, body: &mut [u8]) -> Result<usize, u32> {
    const VALUES: usize = 24;
    let carried = address == 0;
    if address % 4 != 0 || body.len() % 4 != 0 || body.len() < VALUES || carried == (body.len() == VALUES) {
        return Err(INVALID);
    }
    let r: [u32; 6] = ::core::array::from_fn(|n| word(body, 4 * n));
    let at = if carried { body[VALUES..].as_ptr() as u32 } else { address };
    // what the computer wrote is still in the data cache, wherever it wrote it
    cache::clean(cache::RAM, (cache::RAM_END - cache::RAM) as usize);
    cache::invalidate_code();
    // SAFETY: none: the computer answers for the address, as it does for what it writes to memory.
    let routine: extern "C" fn(u32, u32, u32, u32, u32, u32) -> u32 = unsafe { ::core::mem::transmute(at as usize) };
    let result = routine(r[0], r[1], r[2], r[3], r[4], r[5]);
    body[..4].copy_from_slice(&result.to_le_bytes());
    Ok(4)
}

/// The program's memory, its heap and its stack.
fn ours(address: u32, length: usize) -> bool {
    unsafe extern "C" {
        static __program_start: u8;
        static __stack_top: u8;
    }
    let (start, end) = (&raw const __program_start as u32, &raw const __stack_top as u32);
    address < end && (address >= start || length as u32 > start - address)
}

/// Memory or registers (spaces 0 and 1) in pieces of `width`, or one SPR (2).
fn access(space: u8, width: u32, address: u32, data: &mut [u8], write: bool) -> Result<(), u32> {
    let length = data.len() as u32;
    let wraps = length != 0 && address.checked_add(length - 1).is_none();
    if !matches!(width, 1 | 2 | 4) || length % width != 0 || space != 2 && address % width != 0 || wraps {
        return Err(RANGE);
    }
    match space {
        2 if width != 4 || length != 4 || address > 0xffff => return Err(RANGE),
        2 if write => spr::write(address, word(data, 0)),
        2 => data.copy_from_slice(&spr::read(address).to_le_bytes()),
        0 | 1 => {
            for (i, piece) in data.chunks_mut(width as usize).enumerate() {
                let at = address as usize + i * width as usize;
                // SAFETY: aligned; whether anything is there is the business of who asks.
                unsafe {
                    match (width, write) {
                        (1, false) => piece[0] = (at as *const u8).read_volatile(),
                        (1, true) => (at as *mut u8).write_volatile(piece[0]),
                        (2, false) => piece.copy_from_slice(&(at as *const u16).read_volatile().to_le_bytes()),
                        (2, true) => (at as *mut u16).write_volatile(u16::from_le_bytes([piece[0], piece[1]])),
                        (_, false) => piece.copy_from_slice(&(at as *const u32).read_volatile().to_le_bytes()),
                        (_, true) => (at as *mut u32).write_volatile(word(piece, 0)),
                    }
                }
            }
        }
        _ => return Err(UNSUPPORTED),
    }
    Ok(())
}

fn info(to: &mut Text) -> fmt::Result {
    write!(
        to,
        "{{\"protocol\":1,\"board\":\"vision-211646\",\"build_id\":\"{}\",\"max_payload\":{MOST},\"cpu_hz_estimate\":{},\"link\":\"{}\",\
         \"usb_speed\":\"{}\",\"log_dropped\":{}",
        option_env!("APX_BUILD_ID").unwrap_or("development"),
        match clock::pll() {
            clock::Pll::Mhz144 => 144_000_000,
            clock::Pll::Mhz192 => clock::FASTER_HZ,
            clock::Pll::Mhz96 => 96_000_000,
            clock::Pll::Other => 0,
        },
        core::product(),
        if super::high_speed() { "high" } else { "full" },
        console::dropped(),
    )?;
    if let Some(c) = exception::previous() {
        write!(
            to,
            ",\"previous_exception\":{{\"vector\":{},\"name\":\"{}\",\"spr20\":{},\"spr30\":{},\"spr40\":{},\"sp\":{},\"lr\":{},\"fp\":{},\"stack\":{:?}}}",
            c.vector, exception::name(c.vector), c.spr20, c.spr30, c.spr40, c.sp, c.lr, c.fp, c.stack,
        )?;
    }
    to.write_str("}")
}
