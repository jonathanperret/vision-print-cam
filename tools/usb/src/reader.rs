//! The flash reader `camdump` uploads to the camera's on-chip RAM: 2 requests, the chip's ID and a read.
//!
//! The commands' code is that of `tools/flstub.py` and `tools/stub_build.py` of github.com/tbelbek/luxorparts-kdc030d-re (commit
//! c3850025e9d35122e485c467772e3d529150aca6; MIT licence, ../LICENSE-flash-reader), which can also erase and program. Those requests
//! are left out here, not refused: this program sends the flash chip 9f, 03, addresses and ff, and has no code to send it anything else.
//!
//! The BootROM's loader calls it with the request's address in r3. The request, in words: magic, sequence, command (0: set the
//! controller up and read the ID; 1: read), address, length, status (0 is good), flags, then the data. The registers are saved below it.
use std::collections::HashMap;

pub const MAGIC: u32 = 0x5258_5041;

/// Registers to change: which, the bits, their value.
const SETUP_BITS: [(u32, u32, u32); 7] = [
    (0x8850, 0xf000_0000, 0x3000_0000), (0x8844, 8, 0), (0x8840, 0x10_0000, 0), (0x8344, 0x30_0000, 0x10_0000),
    (0x8100, 0xd00, 0xd00), (0x8040, 0xd00, 0), (0x8000, 0x400, 0x400),
];
/// The SPI controller, chip select high.
const SPI: u32 = 0x9000;
const DESELECT: u32 = 0x4000;
const WATCHDOG: u32 = 0x880c;

/// An assembler for the few OpenRISC instructions needed.
struct Asm {
    base: u32,
    words: Vec<u32>,
    labels: HashMap<&'static str, usize>,
    jumps: Vec<(usize, &'static str)>,
}
impl Asm {
    fn put(&mut self, op: u32, d: u32, a: u32, low: u32) {
        self.words.push(op << 26 | d << 21 | a << 16 | low & 0xffff);
    }
    /// A store, or a move to a special register: the offset is in two parts.
    fn split(&mut self, op: u32, a: u32, b: u32, offset: u32) {
        self.put(op, offset >> 11 & 31, a, b << 11 | offset & 0x7ff);
    }
    fn addi(&mut self, d: u32, a: u32, value: i32) {
        self.put(0x27, d, a, value as u32);
    }
    fn andi(&mut self, d: u32, a: u32, value: u32) {
        self.put(0x29, d, a, value);
    }
    fn ori(&mut self, d: u32, a: u32, value: u32) {
        self.put(0x2a, d, a, value);
    }
    fn srli(&mut self, d: u32, a: u32, bits: u32) {
        self.put(0x2e, d, a, 1 << 6 | bits);
    }
    fn load(&mut self, d: u32, a: u32, offset: u32) {
        self.put(0x21, d, a, offset);
    }
    fn store(&mut self, a: u32, offset: u32, b: u32) {
        self.split(0x35, a, b, offset);
    }
    fn get(&mut self, d: u32, register: u32) {
        self.put(0x2d, d, 0, register);
    }
    fn set(&mut self, register: u32, b: u32) {
        self.split(0x30, 0, b, register);
    }
    fn constant(&mut self, d: u32, value: u32) {
        self.put(6, d, 0, value >> 16);
        if value & 0xffff != 0 {
            self.ori(d, d, value);
        }
    }
    fn label(&mut self, name: &'static str) {
        self.labels.insert(name, self.words.len());
    }
    fn nop(&mut self) {
        self.words.push(0x1500_0000);
    }
    /// 0: jump, 1: call, 4: jump if the flag is set. Each is followed by a no-operation.
    fn jump(&mut self, op: u32, to: &'static str) {
        self.jumps.push((self.words.len(), to));
        self.put(op, 0, 0, 0);
        self.nop();
    }
    /// Set the flag if ra compares so with the value: 0 equal, 1 not equal, 3 at least (unsigned).
    fn compare(&mut self, how: u32, a: u32, value: u32) {
        self.put(0x2f, how, a, value);
    }
    fn write(&mut self, register: u32, value: u32) {
        self.constant(2, value);
        self.set(register, 2);
    }
    fn update(&mut self, register: u32, bits: u32, value: u32) {
        self.get(2, register);
        self.constant(3, !bits);
        self.put(0x38, 2, 2, 3 << 11 | 3);
        self.constant(3, value & bits);
        self.put(0x38, 2, 2, 3 << 11 | 4);
        self.set(register, 2);
    }
    /// One byte to the flash chip, r3, or from it if `receive`, in r11; to `done` if the controller does not answer.
    fn exchange(&mut self, receive: bool) {
        self.addi(4, 0, if receive { 0x80 } else { 0 });
        self.jump(1, "byte");
        self.compare(1, 8, 0);
        self.jump(4, "done");
    }
    fn send(&mut self, value: i32) {
        self.addi(3, 0, value);
        self.exchange(false);
    }
    /// Bytes from the flash chip to the request's data, until the flag is set by `end` (r20 counts), then to `done`.
    fn receive(&mut self, [again, enough]: [&'static str; 2], end: impl Fn(&mut Asm)) {
        self.addi(20, 0, 0);
        self.label(again);
        end(self);
        self.jump(4, enough);
        self.addi(3, 0, 0xff);
        self.exchange(true);
        self.put(0x38, 6, 16, 20 << 11);
        self.split(0x36, 6, 11, 28);
        self.addi(20, 20, 1);
        self.jump(0, again);
        self.label(enough);
        self.update(SPI, DESELECT, DESELECT);
        self.jump(0, "done");
    }
    fn finish(mut self) -> Vec<u8> {
        for (at, name) in self.jumps {
            self.words[at] |= (self.labels[name] as i32 - at as i32) as u32 & 0x3ff_ffff;
        }
        self.words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }
}

/// The registers saved below the request, in this order, and given back.
const SAVED: [u32; 8] = [1, 2, 9, 10, 14, 16, 18, 20];

pub fn build(base: u32) -> Vec<u8> {
    let mut a = Asm { base, words: Vec::new(), labels: HashMap::new(), jumps: Vec::new() };
    debug_assert!(a.base % 4 == 0); // jumps are relative: the base only matters for its alignment
    a.addi(11, 3, -0x100);
    for (n, &register) in SAVED.iter().enumerate() {
        a.store(11, 4 * n as u32, register);
    }
    a.addi(1, 3, -0x110); // the stack
    a.ori(16, 3, 0); // r16: the request
    a.constant(2, 0x5500); // the watchdog off
    a.set(WATCHDOG, 2);
    a.constant(2, 1); // status: not done
    a.store(16, 20, 2);
    a.load(5, 16, 0);
    a.constant(6, MAGIC);
    a.put(0x39, 1, 5, 6 << 11);
    a.jump(4, "return");
    a.load(17, 16, 8);
    a.load(18, 16, 12);
    a.load(19, 16, 16);
    a.compare(0, 17, 0);
    a.jump(4, "identify");
    a.compare(0, 17, 1);
    a.jump(4, "read");
    a.jump(0, "return");

    a.label("identify");
    for (register, bits, value) in SETUP_BITS {
        a.update(register, bits, value);
    }
    for (register, value) in [(SPI, 0x0111_5005), (0x9004, 0), (0x9008, 0), (0x900c, 0), (0x9244, 0x03ff_0000), (0x9248, 0), (0x924c, 5)] {
        a.write(register, value);
    }
    for register in (0x9250..0x9280).step_by(4) {
        a.write(register, 0);
    }
    for (register, value) in [(0x9260, 0xffff), (0x9264, 0xffff_ffff), (0x926c, 0x0fff_ffff), (0x9270, 0x0fff_ffff)] {
        a.write(register, value);
    }
    a.update(SPI, DESELECT, DESELECT);
    a.update(SPI, DESELECT, 0);
    a.send(0x9f);
    a.receive(["next id", "id end"], |a| a.compare(3, 20, 3));

    a.label("read");
    a.update(SPI, DESELECT, 0);
    a.send(0x03);
    for bits in [16, 8, 0] {
        if bits > 0 { a.srli(3, 18, bits) } else { a.ori(3, 18, 0) }
        a.andi(3, 3, 0xff);
        a.exchange(false);
    }
    a.receive(["next byte", "bytes end"], |a| a.put(0x39, 3, 20, 19 << 11));

    a.label("done");
    a.update(SPI, DESELECT, DESELECT);
    a.store(16, 20, 8);
    a.label("return");
    a.addi(11, 1, 0x10);
    for (n, &register) in SAVED.iter().enumerate() {
        a.load(register, 11, 4 * n as u32);
    }
    a.put(0x11, 0, 0, 9 << 11);
    a.nop();

    // r3: the byte; r4: 80 to receive. Gives r11 and, in r8, 0 or 2 (no answer). Feeds the watchdog if it is on.
    a.label("byte");
    a.get(5, SPI);
    a.constant(2, !0x80);
    a.put(0x38, 5, 5, 2 << 11 | 3);
    a.put(0x38, 5, 5, 4 << 11 | 4);
    a.set(SPI, 5);
    a.set(0x9250, 3);
    a.addi(6, 0, 1);
    a.set(0x9244, 6);
    a.constant(7, 0x0008_0000);
    a.label("wait");
    a.get(2, WATCHDOG);
    a.compare(0, 2, 0);
    a.jump(4, "fed");
    a.write(WATCHDOG, 0x0005_001d);
    a.label("fed");
    a.get(5, 0x9248);
    a.andi(5, 5, 1);
    a.compare(1, 5, 0);
    a.jump(4, "exchanged");
    a.addi(7, 7, -1);
    a.compare(0, 7, 0);
    a.jump(4, "no answer");
    a.jump(0, "wait");
    a.label("exchanged");
    a.get(11, 0x9250);
    a.addi(8, 0, 0);
    a.put(0x11, 0, 0, 9 << 11);
    a.nop();
    a.label("no answer");
    a.addi(8, 0, 2);
    a.put(0x11, 0, 0, 9 << 11);
    a.nop();
    a.finish()
}
