//! Sensor side: wake-up, ID read and register table of the two ID 39 sensors, register write by register write as the stock firmware does
//! it (the address of the stock instruction is beside each write; listing: `re/`, analysis: `re/sensor/notes.md`). [`crate::camera`] puts these
//! steps in order; use them directly only for a program with its own buffers.
//!
//! Every public function that writes is kept out of line: the checks of the built images tell this file's writes by the function they are in.
//!
//! Pins this module may write: bank D bits 1..15 only. [`pin_set`] / [`pin_clear`] take register and mask as const generics and
//! refuse at compile time anything else (PD0 is a printer motor phase; the other banks hold the printer, the LED, PE15).
use crate::spr::{read, write};
use crate::stock_tables::*;
use jt5295::{service, time::{delay_ms, ticks}};

/// Pairs in the ID 39 register table: what [`program_id39`] returns when it wrote them all.
pub const TABLE_PAIRS: u32 = STK39_PAIRS;

pub const ACK: u8 = 0;
pub const NACK: u8 = 1;
pub const TIMEOUT: u8 = 2;
pub const SKIPPED: u8 = 3;
pub const RESULT_NAMES: [&str; 4] = ["ack", "NACK", "TIMEOUT", "-"];

/// Stock record bytes +64..+71 at flash 0x7ec94 + 72 n: id, write address, read address, id register.
#[derive(Clone, Copy)]
pub struct Profile {
    pub id: u8,
    pub write_address: u8,
    #[allow(dead_code)] // as in the stock record; the read address used is write address | 1, as the stock code does
    pub read_address: u8,
    pub id_register: u8,
}
pub const PROFILES: [Profile; 4] = [
    // the one fitted in this camera first: each of the others costs 20 ms
    Profile { id: 0x39, write_address: 0x42, read_address: 0x43, id_register: 0x01 },
    Profile { id: 0x3a, write_address: 0xdc, read_address: 0xdd, id_register: 0xfc },
    Profile { id: 0x35, write_address: 0x78, read_address: 0x79, id_register: 0xf1 },
    Profile { id: 0x20, write_address: 0xdc, read_address: 0xdd, id_register: 0xfc },
];

#[derive(Clone, Copy)]
pub struct Phase {
    pub result: u8,
    pub status: u8,
}
const SKIP: Phase = Phase { result: SKIPPED, status: 0 };
#[derive(Clone, Copy)]
pub struct IdRead {
    pub address_w: Phase,
    pub reg: Phase,
    pub stop1: Phase,
    pub address_r: Phase,
    pub data: Phase,
    pub stop2: Phase,
    pub value: u8,
}
impl IdRead {
    pub const fn new() -> Self {
        IdRead { address_w: SKIP, reg: SKIP, stop1: SKIP, address_r: SKIP, data: SKIP, stop2: SKIP, value: 0 }
    }
}

pub const REGS: [u32; 21] = [
    0x8868, 0x8348, 0x8850, 0x8848, 0x884c, 0x9090, 0x9094, 0x90a0, 0x90a4, 0x9098, 0x800c, 0x804c, 0x808c, 0x80cc, 0x810c, 0x814c,
    0x81cc, 0x820c, 0x838c, 0x8004, 0x8044,
];
pub fn snapshot() -> [u32; 21] {
    REGS.map(read)
}

const fn pin_ok(reg: u32, bits: u32) -> bool {
    ((reg >= 0x8000 && reg <= 0x833c) || (reg >= 0x8380 && reg <= 0x83bc)) && ((reg >> 2) & 15) == 3 && bits != 0 && bits & !0xfffe == 0
}
#[inline(always)]
fn pin_set<const REG: u32, const BITS: u32>() {
    const { assert!(pin_ok(REG, BITS), "bank D bits 1..15 only") };
    write(REG, read(REG) | BITS);
}
#[inline(always)]
fn pin_clear<const REG: u32, const BITS: u32>() {
    const { assert!(pin_ok(REG, BITS), "bank D bits 1..15 only") };
    write(REG, read(REG) & !BITS);
}

/// PB6, the print head supply, read only (stock gpio_read 0x020284e4).
pub fn printer_supply_high() -> bool {
    read(0x8004) & 0x40 != 0
}

// 0x8868 supply output 1 (stock 0x020275f0, case 1 at 0x02027654)
fn supply1(on: bool) {
    let mut v = read(0x8868);
    if on {
        v = (v & !0xf80) | (20 << 7) | 0x1000; // 0x02027660..0x02027670
    } else {
        v &= !0x1000; // 0x02027678
    }
    write(0x8868, v); // 0x020276f0 / 0x0202771c
}
// supply output 0 (stock case 0 at 0x0202762c)
fn supply0_on_id39() {
    let v = (read(0x8868) & !0x1f) | 0x20 | STK39_SUPPLY0_CODE; // 0x02027638..0x02027644
    write(0x8868, v); // 0x020276f0
}
fn mux_mclk() {
    write(0x8348, (read(0x8348) & !0xc00) | (2 << 10)); // pin mux 15, value 2: 0x02028168
}
fn mux_i2c(value: u32) {
    write(0x8348, (read(0x8348) & !7) | (value & 7)); // pin mux 18: 0x020281b0
}
fn pd1_configure_output() {
    pin_set::<0x838c, 2>(); // 0x02033040
    pin_clear::<0x810c, 2>(); // 0x02033050
    pin_clear::<0x814c, 2>(); // 0x02033060
    pin_clear::<0x804c, 2>(); // 0x02033070: output
    pin_clear::<0x81cc, 2>(); // 0x02033080
    pin_clear::<0x820c, 2>();
    pin_clear::<0x808c, 2>(); // 0x02033090: pull-up off
    pin_clear::<0x80cc, 2>(); //              pull-down off
}
#[inline(never)]
fn pd1_write(high: bool) {
    if high { pin_set::<0x800c, 2>() } else { pin_clear::<0x800c, 2>() } // 0x0203324c
}

/// At least `ms`, with `between` called meanwhile.
fn wait(ms: u32, between: &mut dyn FnMut()) {
    let start = ticks();
    let whole = jt5295::time::ms(ms);
    while ticks().wrapping_sub(start) < whole {
        between();
        delay_ms(1);
    }
}

/// The waits here and in [`bus_setup`] and [`id_read`] are a fifth of the stock firmware's 50 and 20 ms: on the camera a twenty-fifth was still
/// enough, for both lenses, and none at all was not.
/// Stock 0x02049048: index 0 at 0x02049110, index 1 at 0x020490a0.
#[inline(never)]
pub fn select(index: u32, between: &mut dyn FnMut()) {
    jt5295::cold::sensors_ready(); // supply output 0, on since the stock boot (0x02027ae8) or our own start
    if index == 0 {
        supply1(true);
        wait(10, between);
        pd1_configure_output();
        pd1_write(false);
        wait(10, between);
        pd1_write(true);
        wait(4, between);
        pd1_write(false);
    } else {
        pd1_configure_output();
        pd1_write(true);
        wait(10, between);
        supply1(false);
        wait(10, between);
        supply1(true);
        wait(4, between);
        supply1(false);
    }
}

// I2C controller primitives (stock 0x0202b68c..0x0202b7d4), waits bounded to about 3 ms.
const I2C_WAIT_TICKS: u32 = 99;
fn wait_done(phase: &mut Phase) -> bool {
    let end = ticks().wrapping_add(I2C_WAIT_TICKS);
    loop {
        let status = read(0x90a4);
        if status & 1 != 0 {
            break;
        }
        if ticks().wrapping_sub(end) as i32 >= 0 {
            phase.result = TIMEOUT;
            phase.status = status as u8;
            return false;
        }
    }
    write(0x90a0, read(0x90a0) | 1);
    phase.status = read(0x90a4) as u8;
    phase.result = if phase.status & 0x80 != 0 { NACK } else { ACK };
    true
}
fn bus_start() {
    write(0x90a0, 0x80); // 0x0202b68c
}
fn bus_stop(phase: &mut Phase) -> bool {
    write(0x90a0, 0x40); // 0x0202b6a8
    wait_done(phase)
}
fn bus_send(byte: u32, phase: &mut Phase) -> bool {
    write(0x909c, byte & 255); // 0x0202b734
    write(0x90a0, read(0x90a0) | 0x10);
    wait_done(phase)
}
fn bus_receive(phase: &mut Phase, value: &mut u8) -> bool {
    write(0x90a0, read(0x90a0) | 0x28); // 0x0202b784
    if !wait_done(phase) {
        return false;
    }
    *value = read(0x9098) as u8;
    true
}

/// Stock 0x0202f428 (through 0x02032cd0).
#[inline(always)]
fn mclk<const HZ: u32>() {
    write(0x8850, read(0x8850) & !0x0400_0000); // 0x0202f440..54
    write(0x8850, read(0x8850) | 0x0400_0000); // 0x0202f458..64
    mux_mclk(); // 0x0202f46c
    pin_set::<0x810c, 0x0400>(); // 0x0202f47c
    pin_clear::<0x804c, 0x0400>(); // 0x0202f48c
    write(0x8848, read(0x8848) & !0x20); // 0x0202f498..a4
    write(0x884c, read(0x884c) & !0x1f00); // 0x0202f4ac..b4
    write(0x884c, read(0x884c) | ((2 * jt5295::clock::hz() / HZ - 1) << 8)); // 0x0202f4b8..d4
}

/// Stock 0x0202f3a4: the DVP pins.
#[inline(never)]
pub fn dvp_pins() {
    mux_mclk(); // 0x0202f3b8
    pin_clear::<0x804c, 0x0400>(); // 0x0202f3c8: PD10 output
    pin_set::<0x804c, 0x5bfc>(); // 0x0202f3d8: PD2..9, 11, 12, 14 inputs
    pin_set::<0x810c, 0x5ffc>(); // 0x0202f3e8
}
/// MCLK at the ID 39 profile's 24 MHz (stock 0x02049420, 0x020495d8).
#[inline(never)]
pub fn mclk_id39() {
    mclk::<STK39_MCLK_HZ>();
}

/// Stock 0x0204917c..0x0204919c: 50 ms, DVP pins, MCLK 16 MHz, I2C 200 kHz, a STOP.
#[inline(never)]
pub fn bus_setup(first_stop: &mut Phase, between: &mut dyn FnMut()) {
    wait(10, between);
    dvp_pins();
    mclk::<16_000_000>();
    mux_i2c(3); // 0x0202b5a4
    pin_set::<0x838c, 0xa000>(); // 0x0202b5b4
    pin_set::<0x810c, 0xa000>(); // 0x0202b5c4
    pin_set::<0x800c, 0xa000>(); // 0x0202b5d4
    pin_clear::<0x804c, 0x2000>(); // 0x0202b5e4: PD13 output
    pin_set::<0x804c, 0x8000>(); // 0x0202b5f4: PD15 input
    pin_set::<0x808c, 0xa000>(); // 0x0202b604: pull-up on
    pin_clear::<0x80cc, 0xa000>(); //              pull-down off
    write(0x9090, jt5295::clock::hz() / (5 * 200_000) - 1); // 0x0202b608..20: 143
    write(0x9094, read(0x9094) | 0x80); // 0x0202b624..30
    let _ = bus_stop(first_stop); // 0x020332f0
    // Not stock: page 0, where the ID is. A program that used the sensor before this one leaves page 1 (`effect_none_id39`); whether the
    // power-down pulse of `select` puts it back is unknown.
    wait(4, between);
    reg_write(0x42, 0xfd, 0x00);
}

/// One ID read as the stock probe loop does it (0x0204930c -> 0x02047be0 -> 0x02033538).
#[inline(never)]
pub fn id_read(p: &Profile, out: &mut IdRead, between: &mut dyn FnMut()) {
    *out = IdRead::new();
    wait(4, between);
    bus_start();
    let ok = bus_send(p.write_address as u32, &mut out.address_w)
        && bus_send(p.id_register as u32, &mut out.reg)
        && bus_stop(&mut out.stop1)
        && {
            bus_start();
            bus_send(p.write_address as u32 | 1, &mut out.address_r)
        }
        && bus_receive(&mut out.data, &mut out.value);
    if ok {
        let _ = bus_stop(&mut out.stop2);
    } else {
        let mut ignored = SKIP;
        let _ = bus_stop(&mut ignored);
    }
}

/// One register write (stock 0x02047b64 -> 0x02033478). ACK, NACK or TIMEOUT.
#[inline(never)]
pub fn reg_write(write_address: u32, reg: u32, value: u32) -> u8 {
    let mut phase = SKIP;
    let mut stop = SKIP;
    let mut result = ACK;
    bus_start();
    for byte in [write_address, reg, value] {
        if !bus_send(byte, &mut phase) || phase.result != ACK {
            result = phase.result;
            break;
        }
    }
    if !bus_stop(&mut stop) && result == ACK {
        result = TIMEOUT;
    }
    result
}

/// One register read, as [`id_read`] reads the ID. `None` if a step was not answered.
#[inline(never)]
pub fn reg_read(write_address: u32, reg: u32) -> Option<u8> {
    let mut phase = SKIP;
    let mut value = 0;
    bus_start();
    let mut ok = bus_send(write_address, &mut phase) && phase.result == ACK && bus_send(reg, &mut phase) && phase.result == ACK && bus_stop(&mut phase);
    if ok {
        bus_start();
        ok = bus_send(write_address | 1, &mut phase) && phase.result == ACK && bus_receive(&mut phase, &mut value);
    }
    let stopped = bus_stop(&mut phase);
    (ok && stopped).then_some(value)
}

/// Stock 0x020493f4..0x020494bc for ID 39. Returns (pairs written, result of the last one).
#[inline(never)]
pub fn program_id39(between: &mut dyn FnMut()) -> (u32, u8) {
    delay_ms(1); // 0x020493f8
    supply0_on_id39(); // 0x0204940c
    delay_ms(1); // 0x02049414
    mclk_id39(); // 0x02049420
    let mut result = ACK;
    let mut n = 0;
    while n < STK39_PAIRS {
        let [r, v] = STK39_TABLE[n as usize];
        result = reg_write(0x42, r as u32, v as u32); // 0x02049494
        if result != ACK {
            break;
        }
        if n == 0 {
            delay_ms(10); // 0x020494a4
        } else if n & 15 == 0 {
            // not stock: watchdog and USB during the 0.1 s the table takes
            service::poll();
            service::waiting();
            between();
        }
        n += 1;
    }
    (n, result)
}

/// Stock 0x020496f4: register 31 = 07 for index 0, 03 for index 1.
#[inline(never)]
pub fn orientation_id39(index: u32) -> u8 {
    reg_write(0x42, 0x31, if index == 0 { 0x07 } else { 0x03 })
}

/// Stock 0x02048cd4..0x02048d44, 0x02048f94: "no effect" (leaves page 1 selected).
#[inline(never)]
pub fn effect_none_id39() -> u8 {
    for [r, v] in [[0xfd, 0x01], [0x47, 0x00], [0x48, 0x00], [0x49, 0x00]] {
        let result = reg_write(0x42, r, v);
        if result != ACK {
            return result;
        }
    }
    ACK
}
