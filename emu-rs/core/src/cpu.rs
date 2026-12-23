//! OpenRISC 1000 (ORBIS32) interpreter for the JT5295: little endian, no branch delay slots, `l.jal` links PC+4
//! (port of the retired C emulator's emu/src/cpu.c). Peripherals are reached through `l.mfspr`/`l.mtspr` only (soc.rs).
//! Time: one cycle per instruction, three more for a taken branch or jump, `l.mul` 3, `l.div` 5.
use crate::{elog, Emu, Host, Region, DDR_BASE, DDR_SIZE, ROM_BASE, ROM_LOADER, ROM_RETURN, ROM_SIZE, SRAM_SIZE, STOP_FAULT, STOP_LOADER, STOP_RETURN, STOP_ROM};

#[inline(always)]
fn compare(op: u32, a: u32, b: u32) -> Option<bool> {
    Some(match op {
        0x0 => a == b,
        0x1 => a != b,
        0x2 => a > b,
        0x3 => a >= b,
        0x4 => a < b,
        0x5 => a <= b,
        0xa => (a as i32) > (b as i32),
        0xb => (a as i32) >= (b as i32),
        0xc => (a as i32) < (b as i32),
        0xd => (a as i32) <= (b as i32),
        _ => return None,
    })
}
#[inline(always)]
fn shift(kind: u32, a: u32, b: u32) -> u32 {
    match kind & 3 {
        0 => a << b,
        1 => a >> b,
        2 => ((a as i32) >> b) as u32,
        _ => a.rotate_right(b),
    }
}

impl<H: Host> Emu<H> {
    /// Exception entry as the SDK's handlers expect it (sdk/src/exception.c): 16-byte slots at address = vector
    /// number, EPCR in SPR 0x20, EEAR in SPR 0x30, ESR in SPR 0x40. Returns false when no handler is installed
    /// (the emulator stops).
    fn exception(&mut self, vector: u32, ea: u32, what: &str) -> bool {
        let v = vector as usize;
        let slot = u32::from_le_bytes([self.sram[v], self.sram[v + 1], self.sram[v + 2], self.sram[v + 3]]);
        elog!(self, "EXCEPTION 0x{:02x} ({}), address {:08x}, r1={:08x} r9={:08x}", vector, what, ea, self.r[1], self.r[9]);
        if self.stock.is_some() {
            let r = self.r;
            elog!(self, "  r2..r8 {:08x} {:08x} {:08x} {:08x} {:08x} {:08x} {:08x}", r[2], r[3], r[4], r[5], r[6], r[7], r[8]);
            elog!(self, "  r11..r15 {:08x} {:08x} {:08x} {:08x} {:08x}", r[11], r[12], r[13], r[14], r[15]);
            elog!(self, "  r16..r31 {:08x?}", &r[16..32]);
        }
        if slot == 0 {
            elog!(self, "no handler installed at 0x{:02x}: stopping", vector);
            self.stop_reason = STOP_FAULT;
            return false;
        }
        self.sprv[0x20] = self.pc;
        self.sprv[0x30] = ea;
        self.sprv[0x40] = self.sprv[0x11];
        self.pc = vector;
        true
    }

    /// Loads outside the DDR fast path: on-chip RAM, BootROM, or nothing.
    #[cold]
    #[inline(never)]
    fn slow_load(&mut self, a: u32, n: u32) -> Option<u32> {
        let (region, o) = self.locate(a, n, false)?;
        let m: &[u8] = match region {
            Region::Ddr => &self.ddr[..],
            Region::Sram => &self.sram[..],
            Region::Extra => &self.extra[..],
            Region::Rom => {
                self.rom_reads += n as u64;
                &self.rom[..]
            }
        };
        let mut v = 0u32;
        for i in (0..n as usize).rev() {
            v = v << 8 | m[o + i] as u32;
        }
        Some(v)
    }
    #[cold]
    #[inline(never)]
    fn slow_store(&mut self, a: u32, n: u32, v: u32) -> bool {
        match self.mem_mut(a, n) {
            Some(m) => {
                m.copy_from_slice(&v.to_le_bytes()[..n as usize]);
                true
            }
            None => false,
        }
    }
    #[cold]
    #[inline(never)]
    fn unaligned(&mut self, pc: u32, cy: u64, ea: u32) {
        if self.log_once(3, pc) {
            self.pc = pc;
            self.cycles = cy;
            elog!(self, "unaligned access to {:08x} (performed; what the chip does is unverified)", ea);
        }
    }

    /// Run until the cycle counter reaches `until` or the emulator stops.
    pub fn run(&mut self, until: u64) {
        let mut pc = self.pc;
        let mut cy = self.cycles;
        let (mut f, mut c) = (self.f, self.cy);
        if self.stop_reason != 0 {
            return;
        }
        // The registers live in a local copy while the loop runs (written back before anything else reads them),
        // and the DDR RAM is reached through a raw pointer: the compiler then knows that a store to emulated memory
        // cannot change the registers or the pointer itself. Every access through `ddr` is preceded by its own
        // bounds check (`o <= DDR_SIZE - n`), as in the C code; nothing in this function frees or moves the RAM.
        // The pointer is taken again after every call that borrows `self` (such a call may itself use the RAM).
        let mut r = self.r;
        let mut ddr: *mut u8 = self.ddr.as_mut_ptr();
        macro_rules! reborrow {
            () => {
                ddr = self.ddr.as_mut_ptr()
            };
        }

        macro_rules! sync {
            () => {{
                self.pc = pc;
                self.cycles = cy;
            }};
        }
        macro_rules! fault {
            ($l:lifetime, $vector:expr, $ea:expr, $what:expr) => {{
                sync!();
                self.r = r;
                if self.exception($vector, $ea, $what) {
                    pc = self.pc;
                    reborrow!();
                    continue $l;
                }
                break $l;
            }};
        }
        macro_rules! illegal {
            ($l:lifetime, $insn:expr) => {{
                sync!();
                if self.log_once(5, pc) {
                    elog!(self, "unknown instruction {:08x} (opcode 0x{:02x})", $insn, $insn >> 26);
                }
                self.r = r;
                if self.exception(0x70, pc, "illegal instruction") {
                    pc = self.pc;
                    reborrow!();
                    continue $l;
                }
                break $l;
            }};
        }
        macro_rules! load {
            ($l:lifetime, $ea:expr, $n:expr) => {{
                let o = $ea.wrapping_sub(DDR_BASE);
                if o <= DDR_SIZE - $n {
                    let mut b = [0u8; 4];
                    // SAFETY: o + $n <= DDR_SIZE was just checked.
                    unsafe { core::ptr::copy_nonoverlapping(ddr.add(o as usize), b.as_mut_ptr(), $n) };
                    u32::from_le_bytes(b)
                } else {
                    match self.slow_load($ea, $n) {
                        Some(v) => {
                            reborrow!();
                            v
                        }
                        None => fault!($l, 0x20, $ea, "bus error: load"),
                    }
                }
            }};
        }
        macro_rules! store {
            ($l:lifetime, $ea:expr, $n:expr, $v:expr) => {{
                #[cfg(feature = "watch")]
                if $ea.wrapping_sub(self.watch.0) < self.watch.1.wrapping_sub(self.watch.0) && self.log_once(35, pc) {
                    sync!();
                    elog!(self, "watch: store {:08x} to {:08x} (r9={:08x})", $v, $ea, r[9]);
                    reborrow!();
                }
                let o = $ea.wrapping_sub(DDR_BASE);
                if o <= DDR_SIZE - $n {
                    // SAFETY: o + $n <= DDR_SIZE was just checked.
                    unsafe { core::ptr::copy_nonoverlapping($v.to_le_bytes().as_ptr(), ddr.add(o as usize), $n) };
                } else {
                    if !self.slow_store($ea, $n, $v) {
                        fault!($l, 0x20, $ea, "bus error: store");
                    }
                    reborrow!();
                }
            }};
        }

        'run: while cy < until {
            let o = pc.wrapping_sub(DDR_BASE);
            let insn: u32 = if o < DDR_SIZE && pc & 3 == 0 {
                // SAFETY: o is a multiple of 4 below DDR_SIZE (itself a multiple of 4), so o + 4 <= DDR_SIZE.
                u32::from_le(unsafe { core::ptr::read_unaligned(ddr.add(o as usize) as *const u32) })
            } else if pc < SRAM_SIZE && pc & 3 == 0 {
                let o = pc as usize;
                u32::from_le_bytes([self.sram[o], self.sram[o + 1], self.sram[o + 2], self.sram[o + 3]])
            } else if self.rom_exec && pc.wrapping_sub(ROM_BASE) < ROM_SIZE && pc & 3 == 0 {
                // stock mode only: the BootROM is executed (the RAM launches never do this)
                let o = (pc - ROM_BASE) as usize;
                if o < 0x400 {
                    // The first 0x400 bytes of the BootROM are missing from the dump (they read zero). INVENTED:
                    // a call into them returns at once with r11 = 0.
                    sync!();
                    if self.log_once(30, pc) {
                        elog!(self, "call into the undumped part of the BootROM at {:08x} from {:08x} (r3={:08x} r4={:08x}): returns 0 at once", pc, r[9].wrapping_sub(4), r[3], r[4]);
                    }
                    r[11] = 0;
                    pc = r[9];
                    continue 'run;
                }
                u32::from_le_bytes([self.rom[o], self.rom[o + 1], self.rom[o + 2], self.rom[o + 3]])
            } else {
                sync!();
                if pc == ROM_RETURN {
                    self.stop_reason = STOP_RETURN;
                } else if pc == ROM_LOADER {
                    self.stop_reason = STOP_LOADER;
                } else if pc.wrapping_sub(ROM_BASE) < ROM_SIZE {
                    elog!(self, "jump into the BootROM at {:08x} from r9={:08x}", pc, r[9]);
                    self.stop_reason = STOP_ROM;
                } else if { self.r = r; self.exception(0x20, pc, "bus error: instruction fetch") } {
                    pc = self.pc;
                    reborrow!();
                    continue 'run;
                }
                break 'run;
            };
            let mut npc = pc.wrapping_add(4);
            // The fields are taken apart only in the arms that use them (as the C macros do).
            macro_rules! rd { () => { ((insn >> 21) & 31) as usize }; }
            macro_rules! ra { () => { ((insn >> 16) & 31) as usize }; }
            macro_rules! rb { () => { ((insn >> 11) & 31) as usize }; }
            macro_rules! si { () => { insn as i16 as i32 as u32 }; }
            macro_rules! ui { () => { insn & 0xffff }; }
            macro_rules! sti { () => { (((insn >> 10) & 0xf800) | (insn & 0x7ff)) as u16 as i16 as i32 as u32 }; }
            macro_rules! target { () => { pc.wrapping_add((((insn << 6) as i32) >> 4) as u32) }; }
            cy += 1;
            match insn >> 26 {
                0x00 => {
                    npc = target!(); // l.j
                    cy += 3;
                }
                0x01 => {
                    r[9] = pc.wrapping_add(4); // l.jal
                    npc = target!();
                    cy += 3;
                }
                0x03 => {
                    if !f {
                        npc = target!(); // l.bnf
                        cy += 3;
                    }
                }
                0x04 => {
                    if f {
                        npc = target!(); // l.bf
                        cy += 3;
                    }
                }
                0x05 => {} // l.nop
                0x06 => {
                    if insn & 0x10000 != 0 {
                        illegal!('run, insn);
                    }
                    r[rd!()] = ui!() << 16; // l.movhi
                }
                0x09 => {
                    npc = self.sprv[0x20]; // l.rfe
                    self.sprv[0x11] = self.sprv[0x40];
                    cy += 3;
                    if self.stock.is_some() {
                        if let Some((saved, flags)) = self.stock_rfe() {
                            let sp = r[1];
                            r = saved;
                            (f, c) = flags;
                            r[1] = sp;
                        }
                    } else if self.irq.is_some() {
                        (r, (f, c)) = self.irq_rfe(r, (f, c));
                    }
                }
                0x11 => {
                    npc = r[rb!()]; // l.jr
                    cy += 3;
                }
                0x12 => {
                    let a = r[rb!()]; // l.jalr
                    r[9] = pc.wrapping_add(4);
                    npc = a;
                    cy += 3;
                }
                0x21 | 0x22 => {
                    // l.lwz l.lws
                    let ea = r[ra!()].wrapping_add(si!());
                    if ea & 3 != 0 {
                        self.unaligned(pc, cy, ea);
                        reborrow!();
                    }
                    r[rd!()] = load!('run, ea, 4);
                }
                0x23 => {
                    let ea = r[ra!()].wrapping_add(si!());
                    r[rd!()] = load!('run, ea, 1);
                }
                0x24 => {
                    let ea = r[ra!()].wrapping_add(si!());
                    r[rd!()] = load!('run, ea, 1) as u8 as i8 as i32 as u32;
                }
                0x25 | 0x26 => {
                    // l.lhz l.lhs
                    let ea = r[ra!()].wrapping_add(si!());
                    if ea & 1 != 0 {
                        self.unaligned(pc, cy, ea);
                        reborrow!();
                    }
                    let a = load!('run, ea, 2);
                    r[rd!()] = if (insn >> 26) == 0x26 { a as u16 as i16 as i32 as u32 } else { a };
                }
                0x27 => {
                    let a = r[ra!()]; // l.addi
                    let b = a.wrapping_add(si!());
                    c = b < a;
                    r[rd!()] = b;
                }
                0x28 => {
                    let a = r[ra!()]; // l.addic
                    let b = a.wrapping_add(si!()).wrapping_add(c as u32);
                    c = if c { b <= a } else { b < a };
                    r[rd!()] = b;
                }
                0x29 => r[rd!()] = r[ra!()] & ui!(),
                0x2a => r[rd!()] = r[ra!()] | ui!(),
                0x2b => r[rd!()] = r[ra!()] ^ si!(),
                0x2c => {
                    r[rd!()] = r[ra!()].wrapping_mul(si!()); // l.muli
                    cy += 2;
                }
                0x2d => {
                    sync!(); // l.mfspr
                    if self.irq.is_some() {
                        (self.f, self.cy) = (f, c); // the bench may show them in SPR 0x18
                    }
                    let a = self.spr_read(r[ra!()] | ui!());
                    r[rd!()] = a;
                    reborrow!();
                    if self.stop_reason != 0 {
                        r[0] = 0;
                        pc = npc;
                        break 'run;
                    }
                }
                0x2e => r[rd!()] = shift(insn >> 6, r[ra!()], insn & 31),
                0x2f => match compare(rd!() as u32, r[ra!()], si!()) {
                    Some(flag) => f = flag,
                    None => illegal!('run, insn),
                },
                0x30 => {
                    sync!(); // l.mtspr
                    if self.stock.is_some() {
                        self.r = r; // stock mode logs callers (flash writes)
                    }
                    self.spr_write(r[ra!()] | (((insn >> 10) & 0xf800) | (insn & 0x7ff)), r[rb!()]);
                    if self.irq.is_some() && r[ra!()] | (((insn >> 10) & 0xf800) | (insn & 0x7ff)) == 0x18 {
                        (f, c) = (r[rb!()] & 0x200 != 0, r[rb!()] & 0x400 != 0); // SPR 0x18 holds the flags
                    }
                    reborrow!();
                    if self.stop_reason != 0 {
                        pc = npc;
                        break 'run;
                    }
                }
                0x35 => {
                    let ea = r[ra!()].wrapping_add(sti!());
                    if ea & 3 != 0 {
                        self.unaligned(pc, cy, ea);
                        reborrow!();
                    }
                    let v = r[rb!()];
                    store!('run, ea, 4, v);
                }
                0x36 => {
                    let ea = r[ra!()].wrapping_add(sti!());
                    let v = r[rb!()];
                    store!('run, ea, 1, v);
                }
                0x37 => {
                    let ea = r[ra!()].wrapping_add(sti!());
                    if ea & 1 != 0 {
                        self.unaligned(pc, cy, ea);
                        reborrow!();
                    }
                    let v = r[rb!()];
                    store!('run, ea, 2, v);
                }
                0x38 => {
                    let a = r[ra!()];
                    let b = r[rb!()];
                    match insn & 0xf {
                        0x0 => {
                            let sum = a.wrapping_add(b);
                            c = sum < a;
                            r[rd!()] = sum;
                        }
                        0x1 => {
                            let sum = a.wrapping_add(b).wrapping_add(c as u32);
                            c = if c { sum <= a } else { sum < a };
                            r[rd!()] = sum;
                        }
                        0x2 => {
                            c = a < b;
                            r[rd!()] = a.wrapping_sub(b);
                        }
                        0x3 => r[rd!()] = a & b,
                        0x4 => r[rd!()] = a | b,
                        0x5 => r[rd!()] = a ^ b,
                        0x6 | 0xb => {
                            r[rd!()] = a.wrapping_mul(b); // l.mul l.mulu
                            cy += 2;
                        }
                        0x8 => r[rd!()] = shift(insn >> 6, a, b & 31),
                        0x9 => {
                            cy += 4; // l.div
                            if b == 0 || (a == 0x8000_0000 && b == 0xffff_ffff) {
                                if self.log_once(4, pc) {
                                    sync!();
                                    elog!(self, "l.div by zero or overflow: result set to 0 (unverified)");
                                    reborrow!();
                                }
                                r[rd!()] = 0;
                            } else {
                                r[rd!()] = ((a as i32) / (b as i32)) as u32;
                            }
                        }
                        0xa => {
                            cy += 4; // l.divu
                            if b == 0 {
                                if self.log_once(4, pc) {
                                    sync!();
                                    elog!(self, "l.divu by zero: result set to 0 (unverified)");
                                    reborrow!();
                                }
                                r[rd!()] = 0;
                            } else {
                                r[rd!()] = a / b;
                            }
                        }
                        0xc => match (insn >> 6) & 0xf {
                            0 => r[rd!()] = a as u16 as i16 as i32 as u32,
                            1 => r[rd!()] = a as u8 as i8 as i32 as u32,
                            2 => r[rd!()] = a & 0xffff,
                            3 => r[rd!()] = a & 0xff,
                            _ => illegal!('run, insn),
                        },
                        0xd => r[rd!()] = a,                      // l.extws l.extwz
                        0xe => r[rd!()] = if f { a } else { b }, // l.cmov
                        0xf => {
                            r[rd!()] = if (insn >> 8) & 1 != 0 {
                                if a != 0 { 32 - a.leading_zeros() } else { 0 } // l.fl1
                            } else if a != 0 {
                                a.trailing_zeros() + 1 // l.ff1
                            } else {
                                0
                            };
                        }
                        _ => illegal!('run, insn),
                    }
                }
                0x39 => match compare(rd!() as u32, r[ra!()], r[rb!()]) {
                    Some(flag) => f = flag,
                    None => illegal!('run, insn),
                },
                _ => illegal!('run, insn),
            }
            r[0] = 0;
            pc = npc;
        }
        sync!();
        self.r = r;
        self.f = f;
        self.cy = c;
    }
}
