//! The USB controller: a Mentor MUSB, polled. Its byte registers are SPR 0xa000 + 4 * offset; those of an endpoint appear once INDEX selects it.
//!
//! The endpoints' packets are in a RAM of 4 KB mapped at 0x8000 (measured, the C SDK's research/usb-musb.md). SPR 0x9850 + 8 * (n - 1) says
//! where the pair of buffers of endpoint n is that the controller sends from in turn, 0x9854 where endpoint 1 receives; SPR 0x9844 has the length
//! of a packet to send, with bit 13 + n, and says which buffer of the pair is next (bit 19 + n; 26 for what endpoint 1 received):
//!
//! | | |
//! |---|---|
//! | 0x8000 | endpoint 0, 64 bytes |
//! | 0x8040, 0x8240 | endpoint 1, both ways: a bulk protocol never has both under way |
//! | 0x8800, 0x8a00 | endpoints 2 and 3 to the computer, by turns |
//! | 0x8c40, 0x8440 | endpoint 4 to the computer, isochronous: there the second is 0x800 below the first (measured) |
//!
//! Endpoint 0's setup packet is read at 0x8000, its data through SPR 0xa080. The stock firmware uses the same registers (0x0202c998 sends on
//! endpoint 1, 0x0202cad4 receives, 0x0202cbe0 sends on 2 to 4).
//!
//! Written after `tusb/dcd_apx.c` and `research/usb-musb.md` of matu6968's [appotech-sdk](https://github.com/matu6968/appotech-sdk) (MIT licence, ../../../LICENSE-appotech-sdk). That
//! file is itself a port of TinyUSB's `dcd_musb.c`, Copyright (c) 2021 Koji Kitayama, 2024 Brent Kowal (Analog Devices, Inc), 2021 Ha Thach
//! (MIT licence, ../../../LICENSE-tinyusb).
use super::{Function, Setup, debug};
use crate::{global::Global, service, spr, time};

const FADDR: u32 = 0x00;
const POWER: u32 = 0x01;
const INTRTX: u32 = 0x02;
const INTRRX: u32 = 0x04;
const INTRTXE: u32 = 0x06;
const INTRRXE: u32 = 0x08;
const INTRUSB: u32 = 0x0a;
const INTRUSBE: u32 = 0x0b;
const INDEX: u32 = 0x0e;
const TXMAXP: u32 = 0x10;
/// TXCSRL; CSR0 of endpoint 0.
const TXCSR: u32 = 0x12;
const TXCSRH: u32 = 0x13;
const RXMAXP: u32 = 0x14;
const RXCSR: u32 = 0x16;
const RXCSRH: u32 = 0x17;
const RXCOUNT: u32 = 0x18;

const SOFT_CONNECT: u8 = 0x40;
const HIGH_SPEED_ENABLE: u8 = 0x20;
const HIGH_SPEED: u8 = 0x10;

// endpoint 0
const RECEIVED: u8 = 0x01;
const TO_SEND: u8 = 0x02;
const STALL_SENT: u8 = 0x04;
const DATA_END: u8 = 0x08;
const SETUP_END: u8 = 0x10;
const STALL: u8 = 0x20;
const TAKEN: u8 = 0x40;
const SETUP_END_SEEN: u8 = 0x80;
// the others
const TX_READY: u8 = 0x01;
const TX_NOT_EMPTY: u8 = 0x02;
const TX_UNDERRUN: u8 = 0x04;
const TX_FLUSH: u8 = 0x08;
const TX_STALL: u8 = 0x10;
const TX_STALL_SENT: u8 = 0x20;
const TX_TOGGLE: u8 = 0x40;
const RX_READY: u8 = 0x01;
const RX_OVERRUN: u8 = 0x04;
const RX_FLUSH: u8 = 0x10;
const RX_STALL: u8 = 0x20;
const RX_STALL_SENT: u8 = 0x40;
const RX_TOGGLE: u8 = 0x80;
const MODE_TX: u8 = 0x20;
const MODE_ISO: u8 = 0x40;

const PACKETS: u32 = 0x9844;
const OUT_BUFFERS: u32 = 0x8040;
/// Endpoints 1 to 4: the first of the buffers to the computer.
const IN_BUFFERS: [u32; 5] = [0, 0x8040, 0x8800, 0x8800, 0x8c40];
const LARGEST: usize = 512;
/// The controller has endpoints up to 6.
const ALL: u8 = 7;

fn rd(offset: u32) -> u8 {
    spr::read(0xa000 + 4 * offset) as u8
}
fn wr(offset: u32, value: u8) {
    spr::write(0xa000 + 4 * offset, value as u32)
}
fn wr16(offset: u32, value: u16) {
    wr(offset, value as u8);
    wr(offset + 1, (value >> 8) as u8);
}
fn received() -> usize {
    rd(RXCOUNT) as usize | (rd(RXCOUNT + 1) as usize) << 8
}

#[derive(Clone, Copy)]
struct Endpoint {
    /// 0: closed.
    size: u16,
    iso: bool,
    stalled: bool,
    /// Since when 2 waits for a packet of 3, or 3 for one of 2.
    blocked: Option<u32>,
}
const CLOSED: Endpoint = Endpoint { size: 0, iso: false, stalled: false, blocked: None };

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Idle,
    /// Data to the computer: how far, and whether an empty packet has to end it.
    In { sent: usize, length: usize, empty: bool },
    /// Data from the computer: how much came.
    Out { got: usize },
}

struct State {
    ready: bool,
    serving: bool,
    function: Option<&'static dyn Function>,
    next: Option<&'static dyn Function>,
    back: Option<time::Deadline>,
    /// The endpoint selected, as far as known.
    index: u8,
    high_speed: bool,
    asleep: bool,
    configuration: u8,
    alternates: [u8; 8],
    /// From the computer, to the computer.
    ends: [[Endpoint; 5]; 2],
    stage: Stage,
    setup: Setup,
    /// The address given, which counts once the request's status stage is over.
    address: Option<u8>,
    answer: Answer,
}
/// Where the data to the computer is.
#[derive(Clone, Copy)]
enum Answer {
    Spare,
    There(&'static [u8]),
    /// A configuration, given as that of the other speed.
    OtherSpeed(&'static [u8]),
}

static STATE: Global<State> = Global::new(State {
    ready: false,
    serving: false,
    function: None,
    next: None,
    back: None,
    index: 0xff,
    high_speed: false,
    asleep: false,
    configuration: 0,
    alternates: [0; 8],
    ends: [[CLOSED; 5]; 2],
    stage: Stage::Idle,
    setup: Setup { kind: 0, request: 0, value: 0, index: 0, length: 0 },
    address: None,
    answer: Answer::Spare,
});
/// A request's data, either way. Only the code of endpoint 0 uses it, and the function it calls for the request.
static SPARE: Global<[u8; LARGEST]> = Global::new([0; LARGEST]);

impl State {
    fn select(&mut self, endpoint: u8) {
        if self.index != endpoint {
            wr(INDEX, endpoint);
            self.index = endpoint;
        }
    }
    /// The endpoint of an address, if it is open.
    fn end(&mut self, address: u8) -> Option<(u8, &mut Endpoint)> {
        let n = address & 15;
        let end = self.ends[(address >> 7) as usize].get_mut(n as usize)?;
        (n != 0 && end.size != 0).then_some((n, end))
    }
    /// The packets dropped, the next one a DATA0, a stall over. Twice, for the two buffers.
    fn clear(&mut self, address: u8) {
        self.select(address & 15);
        for _ in 0..2 {
            if address & 0x80 != 0 { wr(TXCSR, TX_TOGGLE | TX_FLUSH) } else { wr(RXCSR, RX_TOGGLE | RX_FLUSH) }
        }
    }
    /// The packets to the computer dropped, on the endpoint selected; the computer's DATA0/DATA1 count goes on.
    fn drop_packets(&mut self) {
        wr(TXCSR, TX_FLUSH);
        wr(TXCSR, TX_FLUSH);
    }
    fn open(&mut self, address: u8, kind: u8, size: u16) -> bool {
        let (n, to_computer, iso) = (address & 15, address & 0x80 != 0, kind & 3 == 1);
        // endpoint 1 is the only one whose receiving buffers are known
        let fits = if to_computer { (1..=4).contains(&n) } else { n == 1 && !iso };
        if !fits || iso != (n == 4) || size == 0 || size as usize > LARGEST {
            return false;
        }
        self.select(n);
        if to_computer {
            spr::write(0x9850 + 8 * (n as u32 - 1), IN_BUFFERS[n as usize]);
            wr16(TXMAXP, size);
            wr(TXCSRH, if iso { MODE_ISO | MODE_TX } else { 0 });
        } else {
            spr::write(0x9854, OUT_BUFFERS);
            wr16(RXMAXP, size);
            wr(RXCSRH, 0);
        }
        self.clear(address);
        let enable = if to_computer { INTRTXE } else { INTRRXE };
        wr(enable, rd(enable) | 1 << n);
        self.ends[to_computer as usize][n as usize] = Endpoint { size, iso, ..CLOSED };
        true
    }
    fn close(&mut self, address: u8) {
        if let Some((n, end)) = self.end(address) {
            *end = CLOSED;
            self.clear(address);
            if address & 0x80 != 0 {
                wr16(TXMAXP, 0);
                wr(TXCSRH, 0);
                wr(INTRTXE, rd(INTRTXE) & !(1 << n));
            } else {
                wr16(RXMAXP, 0);
                wr(RXCSRH, 0);
                wr(INTRRXE, rd(INTRRXE) & !(1 << n));
            }
        }
    }
    fn close_all(&mut self) {
        for n in 1..5 {
            self.close(n);
            self.close(0x80 | n);
        }
        self.alternates = [0; 8];
    }
    /// The state after a bus reset.
    fn reset(&mut self) {
        self.index = 0xff;
        wr(FADDR, 0);
        wr16(INTRTXE, 1);
        wr16(INTRRXE, 0);
        for n in 1..ALL {
            self.clear(n);
            self.clear(0x80 | n);
        }
        self.ends = [[CLOSED; 5]; 2];
        self.alternates = [0; 8];
        (self.configuration, self.asleep, self.stage, self.address) = (0, false, Stage::Idle, None);
        self.high_speed = rd(POWER) & HIGH_SPEED != 0;
    }

    /// Whether endpoint `n` can take a packet. TX_READY goes as soon as the packet is in one of the two buffers, not when it is sent.
    fn room(&mut self, n: u8) -> bool {
        if n == 2 || n == 3 {
            let other = 5 - n;
            if self.ends[1][other as usize].size != 0 {
                self.select(other);
                if rd(TXCSR) & (TX_READY | TX_NOT_EMPTY) != 0 {
                    // a stream that nobody reads must not hold up the other for ever
                    let now = time::ticks();
                    let since = *self.ends[1][n as usize].blocked.get_or_insert(now);
                    if now.wrapping_sub(since) < 100 {
                        return false;
                    }
                    self.drop_packets();
                }
            }
            self.ends[1][n as usize].blocked = None;
        }
        self.select(n);
        rd(TXCSR) & TX_READY == 0
    }
}

/// `length` bytes to the packet RAM, which takes words; the source may have any alignment. Up to 3 bytes more are written after them.
fn store(to: u32, from: &[u8]) {
    let words = from.len().div_ceil(4);
    let to = core::ptr::without_provenance_mut::<u32>(to as usize);
    let shift = 8 * (from.as_ptr() as usize & 3) as u32;
    let source = (from.as_ptr() as usize & !3) as *const u32;
    // SAFETY: aligned words that hold at least one byte of `from` each, besides the last read of the shifted case, which is left out when it does not.
    unsafe {
        if shift == 0 {
            for i in 0..words {
                to.add(i).write_volatile(source.add(i).read());
            }
        } else {
            let last = (from.as_ptr() as usize + from.len() - 1 & !3) as *const u32;
            let mut now = source.read();
            for i in 0..words {
                let after = source.add(i + 1);
                let next = if after <= last { after.read() } else { 0 };
                to.add(i).write_volatile(now >> shift | next << (32 - shift));
                now = next;
            }
        }
    }
}
fn load(to: &mut [u8], from: u32) {
    let from = core::ptr::without_provenance::<u32>(from as usize);
    for (i, bytes) in to.chunks_mut(4).enumerate() {
        // SAFETY: inside the packet RAM.
        let word = unsafe { from.add(i).read_volatile() };
        if bytes.len() == 4 && bytes.as_ptr() as usize & 3 == 0 {
            unsafe { bytes.as_mut_ptr().cast::<u32>().write(word) };
        } else {
            bytes.copy_from_slice(&word.to_le_bytes()[..bytes.len()]);
        }
    }
}

pub fn can_send(endpoint: u8) -> bool {
    STATE.with(|s| match s.end(endpoint | 0x80) {
        Some((n, end)) if !end.stalled => s.room(n),
        _ => false,
    })
}
pub fn send(endpoint: u8, packet: &[u8]) -> bool {
    STATE.with(|s| {
        let Some((n, &mut end)) = s.end(endpoint | 0x80) else { return false };
        if end.stalled || packet.len() > end.size as usize || !s.room(n) {
            return false;
        }
        if !end.iso {
            wr(TXCSRH, MODE_TX);
        }
        let first = IN_BUFFERS[n as usize];
        let second = if end.iso { first - 0x800 } else { first + 0x200 };
        store(if spr::read(PACKETS) & 1 << (19 + n) != 0 { second } else { first }, packet);
        spr::write(PACKETS, packet.len() as u32 | 1 << (13 + n));
        wr(TXCSR, TX_READY);
        true
    })
}
pub fn all_sent(endpoint: u8) -> bool {
    STATE.with(|s| match s.end(endpoint | 0x80) {
        Some((n, _)) => {
            s.select(n);
            rd(TXCSR) & (TX_READY | TX_NOT_EMPTY) == 0
        }
        None => true,
    })
}
pub fn flush(endpoint: u8) {
    STATE.with(|s| {
        if let Some((n, _)) = s.end(endpoint | 0x80) {
            s.select(n);
            s.drop_packets();
        }
    })
}
pub fn receive(endpoint: u8, to: &mut [u8]) -> Option<usize> {
    STATE.with(|s| {
        let (n, end) = s.end(endpoint & 0x7f)?;
        if end.stalled {
            return None;
        }
        s.select(n);
        // the two directions share their buffers: back to receiving once the controller has the last packet
        if rd(TXCSRH) & MODE_TX != 0 && rd(TXCSR) & TX_READY == 0 {
            wr(TXCSRH, 0);
        }
        // a packet nobody takes stays, and the computer has to wait
        if rd(RXCSR) & RX_READY == 0 {
            return None;
        }
        let length = received().min(to.len());
        load(&mut to[..length], OUT_BUFFERS + if spr::read(PACKETS) & 1 << 26 != 0 { 0x200 } else { 0 });
        wr(RXCSR, 0);
        Some(length)
    })
}
pub fn stall(endpoint: u8, on: bool) {
    STATE.with(|s| {
        let Some((n, end)) = s.end(endpoint) else { return };
        end.stalled = on;
        if !on {
            return s.clear(endpoint);
        }
        s.select(n);
        // without the flush what waits would join the next transfer
        if endpoint & 0x80 != 0 {
            wr(TXCSR, TX_FLUSH);
            wr(TXCSR, TX_STALL);
        } else {
            wr(RXCSR, RX_FLUSH);
            wr(RXCSR, RX_STALL);
        }
    })
}
pub fn stalled(endpoint: u8) -> bool {
    STATE.with(|s| s.end(endpoint).is_some_and(|(_, end)| end.stalled))
}
pub fn packet_size(endpoint: u8) -> usize {
    STATE.with(|s| s.end(endpoint).map_or(0, |(_, end)| end.size as usize))
}
pub fn high_speed() -> bool {
    STATE.with(|s| s.high_speed)
}
pub fn connected() -> bool {
    STATE.with(|s| s.configuration != 0 && !s.asleep)
}
/// An answer on endpoint 0 is under way.
pub(super) fn answering() -> bool {
    STATE.with(|s| matches!(s.stage, Stage::In { .. }))
}
/// Whether `function` is what the camera is now, or is about to be.
pub fn is(function: &'static dyn Function) -> bool {
    // by the descriptors: statics without content may share an address
    STATE.with(|s| s.next.or(s.function)).is_some_and(|f| f.device() == function.device())
}

pub fn become_function(function: &'static dyn Function) {
    if !STATE.with(|s| s.ready) {
        start_controller();
        service::on_waiting(poll);
        service::on_main(debug::leave_if_asked);
        service::on_stop_last(stop);
        STATE.with(|s| {
            s.reset();
            (s.function, s.ready) = (Some(function), true);
        });
        wr(POWER, HIGH_SPEED_ENABLE | SOFT_CONNECT);
        return;
    }
    leave_bus();
    STATE.with(|s| s.next = Some(function));
}
/// Off the bus; back 0.4 s later if a function is to follow, which is long enough for the computer to see the camera go.
pub(super) fn leave_bus() {
    let (function, configured) = STATE.with(|s| {
        if s.back.is_none() {
            wr(POWER, rd(POWER) & !SOFT_CONNECT);
            s.back = Some(time::Deadline::after_ms(400));
        }
        let configured = s.configuration != 0;
        s.close_all();
        (s.configuration, s.stage, s.address) = (0, Stage::Idle, None);
        (s.function, configured)
    });
    if let (Some(f), true) = (function, configured) {
        f.configured(false);
    }
}
fn stop() {
    STATE.with(|s| {
        if s.ready {
            wr(POWER, rd(POWER) & !SOFT_CONNECT);
            (s.ready, s.configuration, s.back, s.next) = (false, 0, None, None);
        }
    })
}

/// The clocks and the transceiver, as the BootROM does (0x105d20 to 0x105f28); after a launch over USB most of it is so already. The stock
/// firmware's sequence (0x0202ced8) differs: it writes 0x9840 whole, from 0x21307400, and resets the transceiver by 0x8850 bit 16.
fn start_controller() {
    let step = |bits: u32, ms: u32| {
        spr::set(0x9840, bits);
        time::delay_ms(ms);
    };
    spr::clear(0x18, 2);
    spr::clear(0x4800, 0x8000);
    spr::set(0x884c, 0x8000_0000);
    step(0x1_0000, 1);
    spr::update(0x9840, !0xfc0d_f3ff | 0x1080, 0x1080);
    time::delay_ms(1);
    step(0x40, 10);
    step(1, 1);
    step(4, 1);
    spr::update(0x9870, 0xc000_0000, 0x8000_0000);
    spr::update(0x8850, 0x0b00_0000, 0x0300_0000);
    spr::clear(0x8844, 1);
    wr(POWER, rd(POWER) & !SOFT_CONNECT);
    // for the computer to see the camera go; there is nothing to go when the flash's starter has just switched it on: it shows its face then only,
    // not after a reset
    #[cfg(feature = "rt")]
    let was_on = !crate::rt::starter_shows();
    #[cfg(not(feature = "rt"))]
    let was_on = true;
    if was_on {
        time::delay_ms(100);
    }
    spr::clear(0xd840, 1);
    spr::write(0xd804, 31);
    let end = time::Deadline::after_ms(1000);
    while spr::read(0xd804) & 8 == 0 && !end.passed() {
        crate::watchdog::poll();
    }
    spr::write(0xd800, 0xf0);
    spr::write(0xd808, 0);
    spr::set(0xd80c, 0x1800);
    spr::write(0x984c, 0x8000);
    wr16(INTRTXE, 1);
    wr16(INTRRXE, 0);
    wr(INTRUSBE, 7);
}

/// Serves the link: the bus, endpoint 0, then the function. [`service::main`] and [`time::delay_ms`] call it; by itself it is for a program
/// that can serve nothing else just now. Called from inside itself (a function that waits) it does nothing.
pub fn poll() {
    if !STATE.with(|s| s.ready && !core::mem::replace(&mut s.serving, true)) {
        return;
    }
    serve();
    STATE.with(|s| s.serving = false);
}
/// The link served again although the panic may have come out of [`poll`].
pub fn after_panic() {
    STATE.with(|s| s.serving = false)
}
fn serve() {
    // off the bus
    let (back, next) = STATE.with(|s| (s.back, s.next));
    if let Some(back) = back {
        if next.is_some() && back.passed() {
            STATE.with(|s| {
                (s.function, s.next, s.back) = (next, None, None);
                s.reset();
            });
            wr(POWER, HIGH_SPEED_ENABLE | SOFT_CONNECT);
        }
        return;
    }
    let Some(function) = STATE.with(|s| s.function) else { return };

    // reading clears them
    let (bus, sent) = (rd(INTRUSB), rd(INTRTX));
    rd(INTRRX);
    if bus & 4 != 0 {
        let configured = STATE.with(|s| {
            let configured = s.configuration != 0;
            s.reset();
            configured
        });
        if configured {
            function.configured(false);
        }
        return;
    }
    if bus & 2 != 0 {
        STATE.with(|s| s.asleep = false);
    }
    if bus & 1 != 0 {
        STATE.with(|s| s.asleep = true);
    }
    endpoint0(function, sent & 1 != 0);
    STATE.with(|s| {
        for n in 1..5u8 {
            if s.ends[1][n as usize].stalled {
                s.select(n);
                let csr = rd(TXCSR);
                if csr & TX_STALL_SENT != 0 {
                    wr(TXCSR, csr & !(TX_STALL_SENT | TX_UNDERRUN));
                }
            }
            if s.ends[0][n as usize].stalled {
                s.select(n);
                let csr = rd(RXCSR);
                if csr & RX_STALL_SENT != 0 {
                    wr(RXCSR, csr & !(RX_STALL_SENT | RX_OVERRUN));
                }
            }
        }
    });
    if connected() {
        function.poll();
    }
}

fn endpoint0(function: &'static dyn Function, interrupt: bool) {
    let csr = STATE.with(|s| {
        s.select(0);
        let csr = rd(TXCSR);
        if csr & STALL_SENT != 0 {
            wr(TXCSR, 0);
            s.stage = Stage::Idle;
            return 0;
        }
        if csr & SETUP_END != 0 {
            // The computer gave the request up. That cancels an address too ("device not accepting address" otherwise).
            wr(TXCSR, SETUP_END_SEEN);
            (s.stage, s.address) = (Stage::Idle, None);
        }
        // The status stage of the request before is over: the controller says so, or the next request is here.
        let over = csr & RECEIVED != 0 || interrupt && csr & (TO_SEND | DATA_END | SETUP_END) == 0;
        if let (true, Some(address)) = (over, s.address) {
            wr(FADDR, address);
            s.address = None;
        }
        csr
    });
    if csr & RECEIVED != 0 {
        match STATE.with(|s| s.stage) {
            Stage::Out { got } => data(function, got),
            _ => setup(function),
        }
    }
    // An answer goes in packets of 64 bytes: as many as the computer takes at once, for 1 ms at the most, since a program that draws may come
    // here only a few times a picture.
    let start = time::ticks();
    let mut last = start;
    while STATE.with(|s| {
        s.select(0);
        if s.send_answer() {
            last = time::ticks();
        }
        matches!(s.stage, Stage::In { .. })
    }) {
        let now = time::ticks();
        if now.wrapping_sub(last) > 3 || now.wrapping_sub(start) > time::HZ / 1000 {
            break;
        }
    }
}

fn setup(function: &'static dyn Function) {
    if received() != 8 {
        return wr(TXCSR, TAKEN);
    }
    // SAFETY: the packet RAM.
    let b: [u8; 8] = core::array::from_fn(|i| unsafe { core::ptr::without_provenance::<u8>(0x8000 + i).read_volatile() });
    let word = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let setup = Setup { kind: b[0], request: b[1], value: word(2), index: word(4), length: word(6) };
    let length = setup.length as usize;
    STATE.with(|s| (s.stage, s.setup, s.asleep) = (Stage::Idle, setup, false));

    if setup.kind & 0x80 != 0 && length != 0 {
        let answer = answer(function, &setup);
        STATE.with(|s| {
            s.select(0);
            let Some((from, there)) = answer else { return wr(TXCSR, TAKEN | STALL) };
            wr(TXCSR, TAKEN);
            s.answer = from;
            s.stage = Stage::In { sent: 0, length: there.min(length), empty: there < length && there % 64 == 0 };
        });
    } else if length == 0 {
        let good = command(function, &setup, &[]);
        finish(good);
    } else if length > LARGEST {
        wr(TXCSR, TAKEN | STALL);
    } else {
        STATE.with(|s| s.stage = Stage::Out { got: 0 });
        wr(TXCSR, TAKEN);
    }
}
/// The status stage of a request without data to the computer.
fn finish(good: bool) {
    STATE.with(|s| s.select(0)); // the function may have used others
    wr(TXCSR, if good { TAKEN | DATA_END } else { TAKEN | STALL });
}
fn data(function: &'static dyn Function, got: usize) {
    let setup = STATE.with(|s| s.setup);
    let count = received();
    let end = SPARE.with(|to| {
        for at in got..got + count {
            let byte = spr::read(0xa080) as u8;
            if let Some(place) = to.get_mut(at) {
                *place = byte;
            }
        }
        got + count
    });
    if end < setup.length as usize && count == 64 {
        STATE.with(|s| s.stage = Stage::Out { got: end });
        return wr(TXCSR, TAKEN);
    }
    STATE.with(|s| s.stage = Stage::Idle);
    let good = end == setup.length as usize && SPARE.with(|from| command(function, &setup, &from[..end]));
    finish(good);
}

impl State {
    /// The next packet of an answer, if one is due and the one before is gone; whether there was one. Endpoint 0 is selected.
    fn send_answer(&mut self) -> bool {
        let Stage::In { sent, length, empty } = self.stage else { return false };
        if rd(TXCSR) & (TO_SEND | SETUP_END) != 0 {
            return false;
        }
        let end = length.min(sent + 64);
        for at in sent..end {
            let byte = match self.answer {
                Answer::Spare => SPARE.with(|b| b[at]),
                Answer::There(b) => b[at],
                Answer::OtherSpeed(b) => if at == 1 { 7 } else { b[at] },
            };
            spr::write(0xa080, byte as u32);
        }
        let last = end == length && (!empty || sent == length);
        wr(TXCSR, if last { TO_SEND | DATA_END } else { TO_SEND });
        self.stage = if last { Stage::Idle } else { Stage::In { sent: end, length, empty } };
        true
    }
}

/// The data a request wants, and its length.
fn answer(function: &'static dyn Function, setup: &Setup) -> Option<(Answer, usize)> {
    let there = |b: &'static [u8]| Some((Answer::There(b), b.len()));
    let spare = |b: &[u8]| {
        SPARE.with(|to| to[..b.len()].copy_from_slice(b));
        Some((Answer::Spare, b.len()))
    };
    if setup.kind & 0x60 != 0 {
        if (setup.kind, setup.request) == (0xc0, debug::REQUEST) {
            return there(debug::fetch()?);
        }
        let length = SPARE.with(|reply| function.request_in(setup, reply))?;
        return Some((Answer::Spare, length.min(LARGEST)));
    }
    let high_speed = high_speed();
    let configuration = |high_speed| {
        let c = function.configuration(high_speed);
        c.get(..u16::from_le_bytes([c[2], c[3]]) as usize)
    };
    match (setup.kind, setup.request, setup.value >> 8, setup.value as u8) {
        (0x80, 6, 1, 0) => there(function.device()),
        (0x80, 6, 2, 0) => there(configuration(high_speed)?),
        (0x80, 6, 7, 0) => configuration(!high_speed).map(|c| (Answer::OtherSpeed(c), c.len())),
        (0x80, 6, 6, 0) => {
            let d = function.device();
            spare(&[10, 6, d[2], d[3], d[4], d[5], d[6], d[7], d[17], 0])
        }
        (0x80, 6, 3, 0) => spare(&[4, 3, 9, 4]),
        (0x80, 6, 3, index) => {
            let text = function.string(index)?;
            SPARE.with(|to| {
                let mut n = 2;
                for unit in text.encode_utf16().take(126) {
                    to[n..n + 2].copy_from_slice(&unit.to_le_bytes());
                    n += 2;
                }
                (to[0], to[1]) = (n as u8, 3);
                Some((Answer::Spare, n))
            })
        }
        (0x80, 8, ..) => spare(&[STATE.with(|s| s.configuration)]),
        (0x81, 10, ..) => spare(&[*STATE.with(|s| s.alternates).get(setup.index as usize)?]),
        (0x80 | 0x81, 0, ..) => spare(&[0, 0]),
        (0x82, 0, ..) => spare(&[stalled(setup.index as u8) as u8, 0]),
        _ => None,
    }
}

/// A request without data to the computer. False stalls.
fn command(function: &'static dyn Function, setup: &Setup, data: &[u8]) -> bool {
    if setup.kind & 0x60 != 0 {
        if (setup.kind, setup.request) == (0x40, debug::REQUEST) {
            return debug::request(data);
        }
        return function.request_out(setup, data);
    }
    let endpoint = setup.index as u8;
    match (setup.kind, setup.request, setup.value) {
        (0, 5, 0..=127) => {
            STATE.with(|s| s.address = Some(setup.value as u8));
            true
        }
        (0, 9, _) => configure(function, setup.value as u8),
        (1, 11, 0..=255) => choose(function, setup.index as u8, setup.value as u8),
        // the halt feature
        (2, 1, 0) if endpoint & 15 != 0 => {
            let open = packet_size(endpoint) != 0;
            if open {
                stall(endpoint, false);
                function.unstalled(endpoint);
            }
            open
        }
        (2, 3, 0) if endpoint & 15 != 0 => {
            stall(endpoint, true);
            packet_size(endpoint) != 0
        }
        (2, 1 | 3, 0) => true,
        // remote wake-up, which we do not do
        (0, 1, 1) => true,
        _ => false,
    }
}

fn configure(function: &'static dyn Function, value: u8) -> bool {
    let high_speed = high_speed();
    let descriptor = function.configuration(high_speed);
    if value != 0 && value != descriptor[5] {
        return false;
    }
    let before = STATE.with(|s| {
        s.close_all();
        core::mem::replace(&mut s.configuration, 0)
    });
    if before != 0 {
        function.configured(false);
    }
    if value == 0 {
        return true;
    }
    if !open_all(descriptor, None, 0) {
        STATE.with(|s| s.close_all());
        return false;
    }
    STATE.with(|s| s.configuration = value);
    function.configured(true);
    true
}
fn choose(function: &'static dyn Function, interface: u8, alternate: u8) -> bool {
    if STATE.with(|s| s.configuration == 0 || interface as usize >= s.alternates.len()) {
        return false;
    }
    let descriptor = function.configuration(high_speed());
    let mut there = false;
    each_interface(descriptor, |i, a, _| there |= (i, a) == (interface, alternate));
    if !there {
        return false;
    }
    each_interface(descriptor, |i, _, endpoint| {
        if let (true, Some(e)) = (i == interface, endpoint) {
            STATE.with(|s| s.close(e[2]))
        }
    });
    if !open_all(descriptor, Some(interface), alternate) {
        return false;
    }
    STATE.with(|s| s.alternates[interface as usize] = alternate);
    function.interface(interface, alternate);
    true
}
fn open_all(descriptor: &[u8], interface: Option<u8>, alternate: u8) -> bool {
    let mut good = true;
    each_interface(descriptor, |i, a, endpoint| {
        if let (true, true, Some(e)) = (interface.is_none_or(|w| w == i), a == alternate, endpoint) {
            let size = u16::from_le_bytes([e[4], e[5]]) & 0x7ff;
            if !STATE.with(|s| s.open(e[2], e[3], size)) {
                crate::println!("usb: endpoint {:02x} of {size} bytes cannot be", e[2]);
                good = false;
            }
        }
    });
    good
}
/// Calls `f` with each interface's number and alternate setting: once by themselves, then with each of their endpoint descriptors.
fn each_interface(descriptor: &[u8], mut f: impl FnMut(u8, u8, Option<&[u8]>)) {
    let (mut rest, mut now) = (descriptor, None);
    while let Some(&length) = rest.first() {
        if length < 2 || length as usize > rest.len() {
            return;
        }
        let (d, after) = rest.split_at(length as usize);
        rest = after;
        match d[1] {
            4 if d.len() >= 9 => {
                now = Some((d[2], d[3]));
                f(d[2], d[3], None);
            }
            5 if d.len() >= 7 => {
                if let Some((interface, alternate)) = now {
                    f(interface, alternate, Some(d));
                }
            }
            _ => {}
        }
    }
}
/// The product string of what the camera is now.
pub(super) fn product() -> &'static str {
    STATE.with(|s| s.function).and_then(|f| f.string(f.device()[15])).unwrap_or("")
}
