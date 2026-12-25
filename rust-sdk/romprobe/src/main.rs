//! A probe server, for code that cannot be read (the BootROM's first KiB reads as zeros). The computer writes a request into [`REQ`] over the
//! debug link (tools/romprobe.py): an address, a value for every register, a time. The program jumps there with those registers and timer 3
//! running; the timer's interrupt (vector 0x50, which finds the program's registers as they are: ../../re/interrupts.md), any exception, or
//! the code's own return ends the run, and [`RES`] says where it was and what every register held. The computer does the rest.
//!
//! Written: the vectors' slots in on-chip RAM (put back after each run), on-chip RAM 0x3600..0x39ff, timer 3, the interrupt controller,
//! SPR 0x18 and 0x50, PA9 and PB6 (low, after each run: the code run is not known). What the code under test writes is its own business.
#![feature(asm_experimental_arch)]
#![no_std]
#![no_main]

#[allow(dead_code)]
#[path = "../../apx/src/exit.rs"]
mod exit;

use jt5295::{
    console,
    gpio::{Bank, Pin},
    keys::{self, Key},
    println, service, spr, time, usb, watchdog,
};

core::arch::global_asm!(include_str!("stub.s"));
unsafe extern "C" {
    fn probe_run();
    fn probe_return();
    fn probe_entry();
    fn probe_slot();
    fn probe_jump();
    fn selftest_fn();
}

const AREA: usize = 0x3600;
const BEFORE: usize = 0x3780;
const VARS: usize = 0x3800;
const TRAMP: usize = 0x3900;
const SLED_MOST: u32 = 60;
const VECTORS: [u32; 13] = [0x20, 0x30, 0x40, 0x50, 0x60, 0x70, 0x80, 0x90, 0xa0, 0xb0, 0xc0, 0xd0, 0xe0];
const RAM: u32 = 0x0200_0000;

/// What the computer asks. `seq` is written last, and differs from the one before.
#[repr(C)]
pub struct Req {
    seq: u32,
    /// 1: a run. 2: fill `scan_base..+scan_len` with the pattern. 3: only look through it.
    op: u32,
    target: u32,
    /// Timer 3's period, in counts of 8 cycles.
    period: u32,
    /// Instructions of one cycle between the timer's start and the jump.
    sled: u32,
    /// Bits 9 and 10 of SPR 0x18 for the run: the compare flag and the carry.
    flags: u32,
    scan_base: u32,
    scan_len: u32,
    regs: [u32; 32],
}
#[repr(C)]
pub struct Res {
    seq: u32,
    /// 0: the code returned (l.jr r9). 0x50: the timer. Else the exception's number.
    vector: u32,
    epc: u32,
    sr18: u32,
    count: u32,
    spr20: u32,
    spr30: u32,
    r480c: u32,
    regs: [u32; 32],
    /// Words of the scanned memory that were not the pattern (all counted, the first eight given), put right again.
    changed: u32,
    changes: [[u32; 2]; 8],
}

#[unsafe(no_mangle)]
pub static mut REQ: Req = Req { seq: 0, op: 0, target: 0, period: 0, sled: 0, flags: 0, scan_base: 0, scan_len: 0, regs: [0; 32] };
#[unsafe(no_mangle)]
pub static mut RES: Res =
    Res { seq: 0, vector: 0, epc: 0, sr18: 0, count: 0, spr20: 0, spr30: 0, r480c: 0, regs: [0; 32], changed: 0, changes: [[0; 2]; 8] };

fn low(at: usize) -> *mut u32 {
    core::ptr::without_provenance_mut(at)
}
unsafe fn put(at: usize, value: u32) {
    unsafe { low(at).write_volatile(value) }
}
unsafe fn get(at: usize) -> u32 {
    unsafe { low(at).read_volatile() }
}

/// An instruction that raises "illegal instruction" (l.adrp: ../../re/cpu.md), and says where it is: a jump into the pattern is seen at once.
fn pattern(address: u32) -> u32 {
    0x0800_0000 | (address.wrapping_sub(RAM) >> 2) & 0x00ff_ffff
}

fn scan(base: u32, length: u32, fill: bool, res: &mut Res) {
    res.changed = 0;
    let mut at = base & !3;
    let end = base.wrapping_add(length) & !3;
    if at < RAM + 0x10_0000 || end > RAM + 0x3f_0000 || end < at {
        return;
    }
    while at < end {
        let p = at as *mut u32;
        let (found, wanted) = (unsafe { p.read_volatile() }, pattern(at));
        if found != wanted {
            if !fill {
                if res.changed < 8 {
                    res.changes[res.changed as usize] = [at, found];
                }
                res.changed += 1;
            }
            unsafe { p.write_volatile(wanted) };
        }
        at += 4;
        if at & 0xffff == 0 {
            watchdog::poll();
        }
    }
}

/// One run. Everything it changes of ours is put back.
fn run(req: &Req, res: &mut Res) {
    let slot_word = unsafe { (probe_slot as *const u32).read_volatile() };
    let entry = probe_entry as *const () as u32;
    let mut saved = [[0u32; 3]; VECTORS.len()];
    let sr = spr::read(0x18);
    let (found_4800, found_4804, found_50) = (spr::read(0x4800), spr::read(0x4804), spr::read(0x50));
    unsafe {
        for (old, vector) in saved.iter_mut().zip(VECTORS) {
            let at = vector as usize;
            *old = [get(at), get(at + 4), get(at + 8)];
            // l.sw AREA+12(r0),r3; l.ori r3,r0,vector; l.j probe_entry
            put(at, slot_word);
            put(at + 4, 0xa860_0000 | vector);
            put(at + 8, (entry.wrapping_sub(vector + 8) >> 2) & 0x03ff_ffff);
        }
        for n in 1..32 {
            put(BEFORE + 4 * n, req.regs[n]);
            put(AREA + 4 * n, 0);
        }
        let sled = req.sled.min(SLED_MOST) as usize;
        for n in 0..sled {
            put(TRAMP + 4 * n, 0x1500_0000);
        }
        let jump = (TRAMP + 4 * sled) as u32;
        put(jump as usize, (req.target.wrapping_sub(jump) >> 2) & 0x03ff_ffff);
        // the vector in use is ours, interrupts through 0x50 only, flags as asked
        put(VARS, (sr & !0x606 | 0x4002) | req.flags & 0x600);
        put(VARS + 4, sr & !6);
    }
    // the instruction cache emptied: the code just written is the code run (../../re/cpu.md)
    let control = spr::read(0x2000);
    spr::write(0x2000, control & !1);
    spr::write(0x2008, 0);
    spr::write(0x2000, control);
    spr::write(0x50, 0);
    spr::write(0x4800, 0);
    spr::write(0x9830, 0);
    spr::set(0x98b4, 0x20);
    spr::write(0x9838, req.period);
    spr::write(0x9834, 0);
    spr::write(0x4804, found_4804 & !8);
    spr::write(0x4800, 8);
    watchdog::feed();
    unsafe { probe_run() };
    // whatever the code did to the printer's pins: strobe low first, then the head's supply
    Pin::new(Bank::A, 9).output(false);
    Pin::new(Bank::B, 6).output(false);
    spr::write(0x9830, 0);
    spr::write(0x4800, found_4800);
    spr::write(0x4804, found_4804);
    spr::write(0x50, found_50);
    unsafe {
        for (old, vector) in saved.iter().zip(VECTORS) {
            for word in 0..3 {
                put(vector as usize + 4 * word, old[word]);
            }
        }
        res.vector = get(AREA + 0x88);
        res.epc = get(AREA + 0x80);
        res.sr18 = get(AREA + 0x84);
        res.count = get(AREA + 0x8c);
        res.spr20 = get(AREA + 0x90);
        res.spr30 = get(AREA + 0x94);
        res.r480c = get(AREA + 0x98);
        res.regs[0] = 0;
        for n in 1..32 {
            res.regs[n] = get(AREA + 4 * n);
        }
    }
}

fn selftest() {
    let mut req = Req { seq: 0, op: 1, target: selftest_fn as *const () as u32, period: 0, sled: 0, flags: 0, scan_base: 0, scan_len: 0, regs: [0; 32] };
    for n in 1..32 {
        req.regs[n] = 0x1000 * n as u32;
    }
    req.regs[9] = probe_return as *const () as u32;
    let mut res = Res { seq: 0, vector: 0, epc: 0, sr18: 0, count: 0, spr20: 0, spr30: 0, r480c: 0, regs: [0; 32], changed: 0, changes: [[0; 2]; 8] };
    for (period, sled) in [(0, 0), (1, 7), (1, 6), (1, 5), (1, 4), (1, 3), (1, 2), (1, 1), (1, 0), (2, 7), (2, 6), (2, 5), (2, 4), (2, 3), (2, 2), (2, 1), (2, 0), (3, 7), (3, 4), (3, 0), (4, 0), (2000, 0)] {
        (req.period, req.sled) = (period, sled);
        run(&req, &mut res);
        let at = res.epc.wrapping_sub(req.target) as i32;
        println!(
            "ROMPROBE: self {period} {sled}: vector {:x} at fn{:+} ({:08x}) r3..r8 +{} +{} +{} +{} +{} +{} count {} sr {:x}",
            res.vector, at, res.epc,
            res.regs[3].wrapping_sub(0x3000), res.regs[4].wrapping_sub(0x4000), res.regs[5].wrapping_sub(0x5000),
            res.regs[6].wrapping_sub(0x6000), res.regs[7].wrapping_sub(0x7000), res.regs[8].wrapping_sub(0x8000), res.count, res.sr18
        );
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("ROMPROBE PANIC: {info}");
    console::flush();
    watchdog::reset()
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    console::init();
    usb::start();
    keys::start();
    // the stub's last jump goes to the on-chip RAM, which the assembler cannot be told
    let jump = probe_jump as *const () as u32;
    unsafe { (jump as *mut u32).write_volatile((TRAMP as u32).wrapping_sub(jump) >> 2 & 0x03ff_ffff) };
    jt5295::cache::flush(jump & !15, 16);
    println!("ROMPROBE: sr {:08x}, 4800 {:08x}, 4804 {:08x}, base {:08x}", spr::read(0x18), spr::read(0x4800), spr::read(0x4804), spr::read(0x50));
    selftest();
    println!(
        "ROMPROBE: req {:08x} res {:08x} return {:08x} self {:08x} ready",
        &raw const REQ as u32, &raw const RES as u32, probe_return as *const () as u32, selftest_fn as *const () as u32
    );
    let mut last = 0;
    let mut runs = 0u32;
    let mut power = None; // since when POWER is held
    loop {
        service::main();
        while let Some(event) = keys::next_event() {
            if event.key == Key::Power {
                power = event.pressed.then_some(event.ticks);
            }
        }
        if power.is_some_and(|since| time::ticks().wrapping_sub(since) >= time::ms(3000)) {
            println!("ROMPROBE: end");
            exit::to_launcher();
            watchdog::reset(); // nothing to go back to: what the flash holds
        }
        let seq = unsafe { (&raw const REQ.seq).read_volatile() };
        if seq == last {
            continue;
        }
        last = seq;
        // SAFETY: the computer writes the request whole before its number, and waits for the answer's.
        let (req, res) = unsafe { (&*&raw const REQ, &mut *&raw mut RES) };
        match req.op {
            1 => {
                run(req, res);
                scan(req.scan_base, req.scan_len, false, res);
                runs += 1;
                if runs % 256 == 0 {
                    println!("ROMPROBE: {runs} runs, {} ms", time::ticks() / 33);
                }
            }
            2 => scan(req.scan_base, req.scan_len, true, res),
            3 => scan(req.scan_base, req.scan_len, false, res),
            _ => {}
        }
        unsafe { (&raw mut RES.seq).write_volatile(seq) };
    }
}
