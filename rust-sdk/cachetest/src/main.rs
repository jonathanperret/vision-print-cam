//! What the cache operations do (re/cpu.md): are changed lines written back, are lines kept, which way is replaced. Only this program's own memory is
//! touched. The RAM is looked at, and changed under the cache, through memory copy channel 0 (RAM to RAM, right on the camera 2026-12-24).
//! The answers are in the log, over USB.
#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]

use apx::{Board, println};
use jt5295::{cache, spr, time};

const WAY: usize = 4096;
#[repr(C, align(4096))]
struct Area([[u32; WAY / 4]; 6]);
/// Pages 0 to 2: lines that share a set. 3 and 4: only read, to push lines out. 5: what the copies read and write.
static mut AREA: Area = Area([[0; WAY / 4]; 6]);

fn at(page: usize, set: usize) -> *mut u32 {
    unsafe { (&raw mut AREA).cast::<u32>().add(page * WAY / 4 + set * 4) }
}
fn load(p: *const u32) -> u32 {
    unsafe { p.read_volatile() }
}
fn store(p: *mut u32, v: u32) {
    unsafe { p.write_volatile(v) }
}
/// Everything of this set out of the cache, by reading four other lines of it, twice: needs no cache operation.
fn push_out(set: usize) {
    for _ in 0..2 {
        for page in 3..5 {
            load(at(page, set));
        }
    }
}
static mut COPIES_FAILED: u32 = 0;
/// 16 bytes, by the channel, as the stock firmware's copies drive it (0x02027834). Always waited for.
fn copy(from: *const u32, to: *mut u32) {
    spr::write(0x8900, 8);
    spr::write(0x8900, 1);
    spr::write(0x8904, from as u32);
    spr::write(0x8908, to as u32);
    spr::write(0x890c, 15);
    if !time::wait_while(time::ms(10), || spr::read(0x8900) & 2 == 0) {
        unsafe { COPIES_FAILED += 1 }
    }
    spr::set(0x8900, 8);
}
/// The sets of page 5 used for the copies: not those under test.
const SCRATCH: usize = 200;
/// What the RAM holds, whatever the cache says.
fn in_ram(p: *const u32) -> u32 {
    push_out(SCRATCH);
    copy(p, at(5, SCRATCH));
    load(at(5, SCRATCH))
}
/// Changes the RAM and leaves the cache alone.
fn put_in_ram(p: *mut u32, v: u32) {
    store(at(5, SCRATCH + 1), v);
    push_out(SCRATCH + 1);
    copy(at(5, SCRATCH + 1), p);
}

core::arch::global_asm!(
    ".nodelay",
    ".section .text.cache_op, \"ax\"",
    // r3 register, r4 address, r5 SPR 0x1800 meanwhile: one line. No use of the stack, which may be in the cache only.
    ".global cache_op",
    ".type cache_op, @function",
    "cache_op:",
    "l.ori r6, r0, 0x1800",
    "l.mfspr r7, r6, 0",
    "l.mtspr r6, r5, 0",
    "l.nop",
    "l.mtspr r0, r0, 0x181c",
    "l.mtspr r3, r4, 0",
    "l.nop",
    "l.mtspr r6, r7, 0",
    "l.nop",
    "l.jr r9",
    "l.nop",
    // The instruction cache told to forget its lines: r3 = 0x2000's value meanwhile.
    ".global forget_code",
    ".type forget_code, @function",
    "forget_code:",
    "l.ori r6, r0, 0x2000",
    "l.mfspr r7, r6, 0",
    "l.mtspr r6, r3, 0",
    "l.nop",
    "l.mtspr r0, r0, 0x2008",
    "l.nop",
    "l.mtspr r6, r7, 0",
    "l.nop",
    "l.nop",
    "l.jr r9",
    "l.nop",
);
unsafe extern "C" {
    fn cache_op(register: u32, address: u32, control: u32);
    fn forget_code(control: u32);
}

/// Two instructions: r11 = `n`, return.
fn write_code(place: *mut u32, n: u32) {
    store(place, 0x9d60_0000 | n); // l.addi r11, r0, n
    store(unsafe { place.add(1) }, 0x4400_4800); // l.jr r9
    push_out(100);
}

fn word(yes: bool, no: bool) -> &'static str {
    match (yes, no) {
        (true, false) => "yes",
        (false, true) => "NO",
        _ => "UNCLEAR",
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> ! {
    let mut board = Board::init();
    println!("cachetest: data cache {:x}, instruction cache {:x}", spr::read(0x1800), spr::read(0x2000));
    let on = spr::read(0x1800);
    // The method first: a store stays in the cache; the RAM can be changed under it.
    for (name, register) in [("nothing", 0), ("180c", 0x180c), ("1814", 0x1814), ("1804", 0x1804)] {
        for (state, control) in [("on", on), ("off", on & !1)] {
            // four sets, away from each other
            let mut told = [[0u32; 3]; 4];
            for (i, told) in told.iter_mut().enumerate() {
                let set = 20 + 37 * i;
                let line = at(0, set);
                push_out(set);
                put_in_ram(line, 0x11);
                load(line);
                store(line, 0x22);
                let before = in_ram(line);
                if register != 0 {
                    unsafe { cache_op(register, line as u32, control) };
                }
                let after = in_ram(line);
                put_in_ram(line, 0x33);
                *told = [before, after, load(line)];
                push_out(set);
            }
            let all = |n: usize, v: u32| told.iter().all(|t| t[n] == v);
            println!(
                "cachetest: {name}, data cache {state}: store was only in the cache: {}; written back: {}; line kept: {}  {told:x?}",
                word(all(0, 0x11), all(0, 0x22)),
                word(all(1, 0x22), all(1, 0x11)),
                word(all(2, 0x22), all(2, 0x33)),
            );
            if register == 0 {
                break;
            }
        }
    }

    // Which way goes: a, b, a again, then c. Under the cache a and b are changed in the RAM, which tells who is still held. a is asked first.
    let (mut oldest_use, mut oldest_load, mut other) = (0, 0, 0);
    for set in (10..190).step_by(9) {
        let (a, b, c) = (at(0, set), at(1, set), at(2, set));
        push_out(set);
        put_in_ram(a, 1);
        put_in_ram(b, 1);
        load(a);
        load(b);
        load(a);
        put_in_ram(a, 2);
        put_in_ram(b, 2);
        load(c);
        match (load(a), load(b)) {
            (1, 2) => oldest_use += 1,
            (2, _) => oldest_load += 1,
            _ => other += 1,
        }
    }
    println!("cachetest: replaced: the line not used last {oldest_use}, the line loaded first {oldest_load}, other {other}");

    // The instruction cache.
    let place = at(0, 100);
    let code: extern "C" fn() -> u32 = unsafe { core::mem::transmute(place) };
    let control = spr::read(0x2000);
    write_code(place, 1);
    unsafe { forget_code(control & !1) };
    let first = code();
    write_code(place, 2);
    let kept = code();
    unsafe { forget_code(control) };
    let told_on = code();
    unsafe { forget_code(control & !1) };
    println!(
        "cachetest: code: {first}, replaced {kept} (1: the old one runs), after 2008 with the cache on {told_on}, off {}; copies that failed: {}",
        code(),
        unsafe { COPIES_FAILED }
    );
    cache::flush(at(0, 0) as u32, 6 * WAY);
    println!("cachetest: finished");
    loop {
        apx::service();
        while board.keys.next_event().is_some() {}
        if board.quit_asked() {
            apx::exit();
        }
    }
}
