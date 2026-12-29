//! CPU exceptions: a program that dies says where on the UART and leaves a record in the on-chip RAM, which the next start reports; then the
//! chip is reset. The handlers are 16 bytes each in on-chip RAM, at the address that is the exception's number.
//!
//! Ported from `exception.c` of matu6968's [appotech-sdk](https://github.com/matu6968/appotech-sdk): MIT licence, ../../LICENSE-appotech-sdk.
use crate::{global::Global, spr, watchdog};

const RECORD: *mut [u32; 17] = 0x3400 as _;
const PREVIOUS: *mut [u32; 17] = 0x3480 as _;
const EXPECTED: *mut u32 = 0x3470 as _;
const MAGIC: u32 = u32::from_le_bytes(*b"CRSH");
const RESET: u32 = 0x5253_5421;
const SLOTS: [(u32, &str); 11] = [
    (0x20, "bus error"),
    (0x30, "data page fault"),
    (0x40, "instruction page fault"),
    (0x60, "alignment"),
    (0x70, "illegal instruction"),
    (0x90, "data TLB miss"),
    (0xa0, "instruction TLB miss"),
    (0xb0, "range"),
    (0xc0, "syscall"),
    (0xd0, "floating point"),
    (0xe0, "trap"),
];

/// The crash of the run before this one.
#[derive(Clone, Copy, Debug)]
pub struct Crash {
    pub vector: u32,
    /// SPR 0x20 (the address of the instruction), 0x30, 0x40.
    pub spr20: u32,
    pub spr30: u32,
    pub spr40: u32,
    pub sp: u32,
    pub lr: u32,
    pub fp: u32,
    pub stack: [u32; 8],
}
pub fn name(vector: u32) -> &'static str {
    SLOTS.iter().find(|s| s.0 == vector).map_or("unknown", |s| s.1)
}

// r3 = the exception's number. The stack is not touched before the registers are saved. A second exception during the report resets at once.
core::arch::global_asm!(
    ".nodelay",
    ".section .text.exception, \"ax\"",
    ".global exception_common",
    ".type exception_common, @function",
    "exception_common:",
    "l.ori r4, r0, 0x3400",
    "l.lwz r5, 0x70(r4)",
    "l.movhi r6, 0x5253",
    "l.ori r6, r6, 0x5421",
    "l.sfeq r5, r6",
    "l.bf 4f", // a reset is under way: keep still
    "l.nop",
    "l.lwz r5, 4(r4)",
    "l.sfeqi r5, 0",
    "l.bf 1f",
    "l.nop",
    "l.ori r5, r0, 0x39",
    "l.mtspr r0, r5, 0x880c",
    "4: l.j 4b",
    "l.nop",
    "1: l.addi r5, r0, 1",
    "l.sw 4(r4), r5",
    "l.sw 8(r4), r3",
    "l.mfspr r5, r0, 0x20",
    "l.sw 12(r4), r5",
    "l.mfspr r5, r0, 0x30",
    "l.sw 16(r4), r5",
    "l.mfspr r5, r0, 0x40",
    "l.sw 20(r4), r5",
    "l.sw 24(r4), r1",
    "l.sw 28(r4), r9",
    "l.sw 32(r4), r2",
    "l.movhi r1, hi(__stack_top)",
    "l.ori r1, r1, lo(__stack_top)",
    "l.jal exception_report",
    "l.nop",
);
unsafe extern "C" {
    fn exception_common();
}

static SAVED: Global<Option<[[u32; 4]; SLOTS.len()]>> = Global::new(None);

fn slot(vector: u32, word: usize) -> *mut u32 {
    core::ptr::without_provenance_mut(vector as usize + 4 * word)
}

pub(crate) fn install() {
    let handler = exception_common as *const () as u32;
    let mut saved = [[0; 4]; SLOTS.len()];
    for (old, (vector, _)) in saved.iter_mut().zip(SLOTS) {
        // l.ori r3,r0,vector; l.movhi r4,hi(handler); l.ori r4,r4,lo(handler); l.jr r4
        let code = [0xa860_0000 | vector, 0x1880_0000 | handler >> 16, 0xa884_0000 | handler & 0xffff, 0x4400_2000];
        for word in (0..4).rev() {
            unsafe {
                old[word] = slot(vector, word).read_volatile();
                slot(vector, word).write_volatile(code[word]);
            }
        }
    }
    SAVED.set(Some(saved));
}
/// The handlers of whoever started us, for whoever comes next.
pub fn restore() {
    if let Some(saved) = SAVED.get() {
        for (old, (vector, _)) in saved.iter().zip(SLOTS) {
            for word in 0..4 {
                unsafe { slot(vector, word).write_volatile(old[word]) };
            }
        }
        SAVED.set(None);
    }
}
pub(crate) fn expect_reset() {
    unsafe { EXPECTED.write_volatile(RESET) }
}

/// The record a crash left becomes the previous one.
pub(crate) fn boot() {
    unsafe {
        EXPECTED.write_volatile(0);
        let mut record = RECORD.read_volatile();
        if record[0] != MAGIC {
            record[0] = 0;
        }
        record[1] = 0;
        PREVIOUS.write_volatile(record);
        (*RECORD)[0] = 0;
        (*RECORD)[1] = 0;
    }
}
pub fn previous() -> Option<Crash> {
    let r = unsafe { PREVIOUS.read_volatile() };
    (r[0] == MAGIC).then(|| Crash {
        vector: r[2],
        spr20: r[3],
        spr30: r[4],
        spr40: r[5],
        sp: r[6],
        lr: r[7],
        fp: r[8],
        stack: core::array::from_fn(|i| r[9 + i]),
    })
}

fn put(byte: u8) {
    spr::write(0x9088, byte as u32);
    for _ in 0..20_000 {
        if spr::read(0x908c) & 2 != 0 {
            break;
        }
    }
}
fn text(s: &str) {
    s.bytes().for_each(put)
}
fn hex(value: u32) {
    for shift in (0..8).rev() {
        put(b"0123456789abcdef"[(value >> (4 * shift) & 15) as usize])
    }
}
/// On a fresh stack, without `core::fmt`: the program may be damaged.
#[unsafe(no_mangle)]
extern "C" fn exception_report() -> ! {
    unsafe {
        let r = RECORD as *mut u32;
        let sp = r.add(6).read_volatile();
        if (crate::cache::RAM..=crate::cache::RAM_END - 32).contains(&sp) && sp & 3 == 0 {
            for i in 0..8 {
                r.add(9 + i).write_volatile((sp as *const u32).add(i).read_volatile());
            }
        }
        r.write_volatile(MAGIC);
        let vector = r.add(2).read_volatile();
        text("\r\nEXC ");
        hex(vector);
        put(b' ');
        text(name(vector));
        for (label, at) in [(" S20=", 3), (" S30=", 4), (" S40=", 5), (" SP=", 6), (" LR=", 7)] {
            text(label);
            hex(r.add(at).read_volatile());
        }
        text("\r\n");
    }
    watchdog::reset()
}
