//! OpenRISC 1000 (ORBIS32) interpreter for the JT5295: little endian, no branch delay slots, `l.jal` links PC+4
//! (port of the retired C emulator's emu/src/cpu.c). Peripherals are reached through `l.mfspr`/`l.mtspr` only (soc.rs).
//! Behaviour in odd cases and time: as measured on the camera (re/cpu.md). One cycle per instruction, three
//! more for a taken branch or jump, multiply and divide 16. A load or store also takes one, but keeps the memory busy longer: only the
//! next one, or a reader of the loaded value, waits. Two caches of 8 KB (16-byte lines, 2 ways) in front of the DDR RAM.
use crate::{elog, Emu, Host, Region, DDR_BASE, DDR_SIZE, ROM_BASE, ROM_LOADER, ROM_RETURN, ROM_SIZE, SRAM_SIZE, STOP_CPU, STOP_FAULT, STOP_LOADER, STOP_NO_RAM, STOP_RETURN, STOP_ROM};

/// Cycles a cache miss adds, and what is added when the line it replaces had been written to.
const DATA_MISS: u64 = 38;
const DATA_WRITE_BACK: u64 = 23; // measured: 27 when lines are far apart in time, about 18 in a run of stores
const CODE_MISS: u64 = 39;
const DIRTY: u32 = 1 << 31;
/// Which lines a cache holds (for the time; what is in them: cache.rs). Two ways per set, the last used first.
pub(crate) struct Cache([[u32; 2]; 256]);
impl Cache {
    pub(crate) const fn new() -> Self {
        Cache([[u32::MAX >> 1; 2]; 256])
    }
    pub(crate) fn invalidate_all(&mut self) {
        *self = Self::new();
    }
    pub(crate) fn invalidate_range(&mut self, start: u32, lines: u32) {
        for line in (start >> 4)..(start >> 4).saturating_add(lines) {
            for way in &mut self.0[(line & 255) as usize] {
                if *way & !DIRTY == line {
                    *way = u32::MAX >> 1;
                }
            }
        }
    }
    /// The cycles added by an access to `a`.
    #[inline(always)]
    fn touch(&mut self, a: u32, write: bool, miss: u64) -> u64 {
        let line = a >> 4;
        let dirty = (write as u32) << 31;
        let set = &mut self.0[(line & 255) as usize];
        if set[0] & !DIRTY == line {
            set[0] |= dirty;
            return 0;
        }
        let other = set[1];
        set[1] = set[0];
        if other & !DIRTY == line {
            set[0] = other | dirty;
            return 0;
        }
        set[0] = line | dirty;
        miss + if other & DIRTY != 0 { DATA_WRITE_BACK } else { 0 }
    }
}
/// Loads and stores take one cycle, then the memory stays busy (3 cycles in all, on-chip RAM 2; more after a miss) while the CPU goes on.
#[inline(always)]
fn is_load(insn: u32) -> bool {
    matches!(insn >> 26, 0x1b | 0x21..=0x26)
}
#[inline(always)]
fn is_store(insn: u32) -> bool {
    matches!(insn >> 26, 0x33 | 0x35..=0x37)
}
/// Does this instruction read register `loaded` (not 0)? It then waits for the load.
#[inline(always)]
fn reads(insn: u32, loaded: u32) -> bool {
    let (a, b) = ((insn >> 16) & 31, (insn >> 11) & 31);
    match insn >> 26 {
        0x13 | 0x27..=0x2f => a == loaded,
        0x11 | 0x12 => b == loaded,
        0x30 | 0x31 | 0x33 | 0x35..=0x39 => a == loaded || b == loaded,
        _ => false,
    }
}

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
    /// The BootROM's USB loader is entered (0x10385c). Its own stack is in the on-chip RAM, 0x4f6c at reset (0x104864), and the stock
    /// bootstrap gives that stack back before the loader runs (flash 0x584). The loader first changes the clock, with the counts of its waits
    /// in words of its stack (0x1044d8); what the PSRAM does meanwhile is not modelled. Entered with the bootstrap's stack, in the
    /// PSRAM, it did not come up on the camera (2026-12-25).
    fn loader_entered(&mut self, stack: u32) {
        if (0x4000..=0x4f6c).contains(&stack) && stack & 3 == 0 {
            elog!(self, "BootROM loader entered, stack {:08x}", stack);
        } else {
            elog!(self, "BootROM loader entered, stack {:08x}: PROBLEM, not the BootROM's own in the on-chip RAM; on the camera the loader does not come up", stack);
        }
    }

    /// Is the BootROM's code run at `pc`? After a power-on, all of it. In a program launched into RAM too, if there is a BootROM, but for the
    /// USB loader's entry and the place a program returns to: the emulator stops there, since no computer launches the next program.
    #[inline(always)]
    fn rom_runs(&self, pc: u32) -> bool {
        self.rom_exec || (self.rom_loaded && pc != ROM_LOADER && pc != ROM_RETURN)
    }
    /// The instruction at `pc` in the BootROM; its first KiB comes from a file of its own (`load_rom`). `self.pc` and `self.cycles` are up to date; of the registers it gets
    /// what it logs, by value (the interpreter's copy of them stays its own: speed).
    #[cold]
    #[inline(never)]
    fn rom_fetch(&mut self, pc: u32, r1: u32, r2: u32) -> u32 {
        let o = (pc - ROM_BASE) as usize;
        if let Some(&word) = self.rom_hidden.get(o / 4) {
            if pc == crate::stock::ROM_START && self.stock.is_none() {
                elog!(self, "the BootROM's start-up is run by a program in RAM: without the models of a power-on (stock.rs)");
            }
            #[cfg(test)]
            if let Some((_, other)) = self.hidden_word.filter(|w| w.0 == pc) {
                return other;
            }
            return word;
        }
        match pc {
            ROM_LOADER => self.loader_entered(r1),
            crate::stock::ROM_TRY => self.source_tried(r2),
            crate::stock::ROM_SECTOR_READ => self.rom_looks = false,
            crate::stock::ROM_SECTOR_HERE => self.rom_looks = true,
            crate::stock::ROM_SECTOR_PASSED => self.sector_passed_over(),
            _ => {}
        }
        u32::from_le_bytes([self.rom[o], self.rom[o + 1], self.rom[o + 2], self.rom[o + 3]])
    }

    /// Exception entry as the SDK's handlers expect it (sdk/src/exception.c): 16-byte slots at address = vector
    /// number, EPCR in SPR 0x40 (as measured for interrupts), EEAR in SPR 0x30. Returns false when no handler is installed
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
        if self.stock.is_none() && self.sprv[0x18] & 0x4000 == 0 {
            // as for an interrupt (irq.rs): the vectors are the BootROM's then, and the camera was seen to stop
            elog!(self, "exception 0x{:02x} with bit 14 of SPR 0x18 clear: it goes to the BootROM, not to the program's vector; stopping", vector);
            self.stop_reason = STOP_FAULT;
            return false;
        }
        if slot == 0 {
            elog!(self, "no handler installed at 0x{:02x}: stopping", vector);
            self.stop_reason = STOP_FAULT;
            return false;
        }
        self.sprv[0x30] = ea;
        self.sprv[0x40] = self.pc;
        self.pc = vector;
        true
    }

    /// Loads outside the DDR fast path: on-chip RAM, BootROM, or nothing.
    #[cold]
    #[inline(never)]
    fn slow_load(&mut self, a: u32, n: u32) -> Option<u32> {
        if !self.psram_started && a.wrapping_sub(DDR_BASE) < DDR_SIZE {
            self.psram_missing(a);
            return Some(0);
        }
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
        if let Some(m) = self.mem_mut(a, n) {
            m.copy_from_slice(&v.to_le_bytes()[..n as usize]);
            return true;
        }
        if a < SRAM_SIZE && n <= SRAM_SIZE - a {
            // Above the on-chip RAM, where the camera does not hold what is written (0x5000 tried): the store is lost.
            if self.log_once(64, a >> 12) {
                elog!(self, "store to {:08x}, above the on-chip RAM (0..4fff): lost, as on the camera", a);
            }
            return true;
        }
        if !self.psram_started && a.wrapping_sub(DDR_BASE) < DDR_SIZE {
            self.psram_missing(a);
            return true;
        }
        false
    }
    /// The PSRAM is used before its controller was started. What the camera does then is not known: here stores are lost and loads give 0.
    #[cold]
    #[inline(never)]
    pub(crate) fn psram_missing(&mut self, a: u32) {
        if self.log_once(65, 0) {
            elog!(self, "the PSRAM is used ({:08x}) and nothing has started it (registers f800..): stores are lost, loads give 0 (r9={:08x})", a, self.r[9]);
        }
    }
    /// What the camera's CPU does not come back from (re/cpu.md): a load from where there is nothing, a jump to an unaligned address.
    #[cold]
    #[inline(never)]
    fn cpu_stops(&mut self, what: &str, a: u32) {
        elog!(self, "{} {:08x}: the CPU stops (r1={:08x} r9={:08x})", what, a, self.r[1], self.r[9]);
        self.stop_reason = STOP_CPU;
    }
    #[cold]
    #[inline(never)]
    fn unaligned(&mut self, pc: u32, cy: u64, ea: u32) {
        if self.log_once(3, pc) {
            self.pc = pc;
            self.cycles = cy;
            elog!(self, "unaligned access to {:08x}: skipped, as the camera does", ea);
        }
    }

    /// Run until the cycle counter reaches `until` or the emulator stops.
    pub fn run(&mut self, until: u64) {
        if self.contents.is_some() {
            self.run_with::<true>(until)
        } else {
            self.run_with::<false>(until)
        }
    }
    /// `CONTENTS`: through what the caches hold.
    fn run_with<const CONTENTS: bool>(&mut self, until: u64) {
        let mut pc = self.pc;
        let mut cy = self.cycles;
        let (mut f, mut c, mut ov) = (self.f, self.cy, self.ov);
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
        // 0 while the PSRAM is not started: nothing is in the fast path's range then
        let mut ddr_size = if self.psram_started { DDR_SIZE } else { 0 };
        // the cycle at which the memory is free again, the one at which the last load's value is there, and its register (0: none)
        let (mut free, mut ready, mut loaded) = self.memory;
        let mut insn: u32;
        macro_rules! reborrow {
            () => {{
                ddr = self.ddr.as_mut_ptr();
                ddr_size = if self.psram_started { DDR_SIZE } else { 0 };
            }};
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
        // a load or store where there is nothing
        macro_rules! nowhere {
            ($l:lifetime, $ea:expr, $what:expr) => {{
                sync!();
                self.r = r;
                self.cpu_stops($what, $ea);
                break $l;
            }};
        }
        macro_rules! skipped {
            ($l:lifetime, $insn:expr) => {{
                if self.log_once(5, pc) {
                    sync!();
                    elog!(self, "unknown instruction {:08x} (opcode 0x{:02x}): skipped, as the camera does with those tried", $insn, $insn >> 26);
                    reborrow!();
                }
                pc = pc.wrapping_add(4);
                continue $l;
            }};
        }
        macro_rules! unaligned {
            ($l:lifetime, $ea:expr) => {{
                self.unaligned(pc, cy, $ea);
                reborrow!();
                pc = pc.wrapping_add(4);
                continue $l;
            }};
        }
        macro_rules! load {
            ($l:lifetime, $ea:expr, $n:expr) => {{
                let o = $ea.wrapping_sub(DDR_BASE);
                if o < ddr_size && o <= ddr_size - $n {
                    let mut b = [0u8; 4];
                    if CONTENTS && self.sprv[0x1800] & 1 != 0 {
                        if let Some(c) = self.contents.as_mut() {
                            b = c.load($ea, $n, &mut self.ddr[..]);
                            if c.old_data($ea, &self.ddr[..]) && self.log_once(46, pc) {
                                sync!();
                                elog!(self, "OLD DATA: {:08x} read from the data cache, the RAM has changed since", $ea);
                            }
                        }
                        reborrow!();
                    } else {
                        // SAFETY: o + $n <= DDR_SIZE was just checked.
                        unsafe { core::ptr::copy_nonoverlapping(ddr.add(o as usize), b.as_mut_ptr(), $n) };
                    }
                    free = cy + 2 + self.dcache.touch($ea, false, DATA_MISS);
                    ready = free;
                    loaded = (insn >> 21) & 31;
                    u32::from_le_bytes(b)
                } else {
                    match self.slow_load($ea, $n) {
                        Some(v) => {
                            reborrow!();
                            free = cy + 1;
                            ready = cy + 2;
                            loaded = (insn >> 21) & 31;
                            v
                        }
                        None => nowhere!($l, $ea, "load from nowhere,"),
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
                if o < ddr_size && o <= ddr_size - $n {
                    if CONTENTS && self.sprv[0x1800] & 1 != 0 {
                        if let Some(c) = self.contents.as_mut() {
                            c.store($ea, &$v.to_le_bytes()[..$n], &mut self.ddr[..]);
                        }
                        reborrow!();
                    } else {
                        // SAFETY: o + $n <= DDR_SIZE was just checked.
                        unsafe { core::ptr::copy_nonoverlapping($v.to_le_bytes().as_ptr(), ddr.add(o as usize), $n) };
                    }
                    free = cy + 2 + self.dcache.touch($ea, true, DATA_MISS);
                } else {
                    if !self.slow_store($ea, $n, $v) {
                        nowhere!($l, $ea, "store to nowhere,");
                    }
                    reborrow!();
                    free = cy + 1;
                }
            }};
        }

        let mut code_line = u32::MAX; // the last line fetched from
        let mut code = [0u8; 16]; // with CONTENTS and the instruction cache on: what it holds there
        'run: while cy < until {
            let o = pc.wrapping_sub(DDR_BASE);
            insn = if o < ddr_size && pc & 3 == 0 {
                if pc >> 4 != code_line {
                    code_line = pc >> 4;
                    if let Some(trace) = &mut self.code_trace {
                        trace.push(pc);
                    }
                    cy += self.icache.touch(pc, false, CODE_MISS);
                    if CONTENTS && self.sprv[0x2000] & 1 != 0 {
                        if let Some(c) = self.contents.as_mut() {
                            code = c.fetch(code_line, &mut self.ddr[..]);
                            if c.old_code(code_line, &code, &self.ddr[..]) && self.log_once(45, code_line) {
                                sync!();
                                elog!(self, "OLD CODE: the instruction cache holds other instructions at {:08x} than were stored there", pc);
                            }
                        }
                        reborrow!();
                    }
                }
                if CONTENTS && self.sprv[0x2000] & 1 != 0 {
                    let i = (pc & 12) as usize;
                    u32::from_le_bytes([code[i], code[i + 1], code[i + 2], code[i + 3]])
                } else {
                    // SAFETY: o is a multiple of 4 below DDR_SIZE (itself a multiple of 4), so o + 4 <= DDR_SIZE.
                    u32::from_le(unsafe { core::ptr::read_unaligned(ddr.add(o as usize) as *const u32) })
                }
            } else if pc < SRAM_SIZE && pc & 3 == 0 {
                let o = pc as usize;
                u32::from_le_bytes([self.sram[o], self.sram[o + 1], self.sram[o + 2], self.sram[o + 3]])
            } else if pc.wrapping_sub(ROM_BASE) < ROM_SIZE && pc & 3 == 0 && self.rom_runs(pc) {
                sync!();
                let word = self.rom_fetch(pc, r[1], r[2]);
                reborrow!();
                word
            } else {
                sync!();
                if pc == ROM_RETURN {
                    self.stop_reason = STOP_RETURN;
                } else if pc == ROM_LOADER {
                    self.loader_entered(r[1]);
                    self.stop_reason = STOP_LOADER;
                } else if pc.wrapping_sub(ROM_BASE) < ROM_SIZE {
                    elog!(self, "jump into the BootROM at {:08x} from r9={:08x}", pc, r[9]);
                    self.stop_reason = STOP_ROM;
                } else if pc & 3 != 0 {
                    self.r = r;
                    self.cpu_stops("jump to an unaligned address,", pc);
                } else if o < DDR_SIZE {
                    elog!(self, "jump to {:08x}, in the PSRAM, which nothing has started (registers f800..), from r9={:08x}", pc, r[9]);
                    self.stop_reason = STOP_NO_RAM;
                } else {
                    self.r = r;
                    self.cpu_stops("jump to nowhere,", pc);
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
            if cy < free || cy < ready {
                if is_load(insn) {
                    cy = cy.max(free).max(ready);
                } else if is_store(insn) {
                    cy = cy.max(free);
                }
                if cy < ready && loaded != 0 && reads(insn, loaded) {
                    cy = ready;
                }
            }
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
                        r[rd!()] = self.mac as u32; // l.macrc
                        self.mac = 0;
                    } else {
                        r[rd!()] = ui!() << 16; // l.movhi
                    }
                }
                0x02 => fault!('run, 0x70, pc, "illegal instruction (l.adrp)"), // the only one seen to raise an exception on the camera
                0x08 => {} // l.sys and l.trap do nothing on the camera; l.msync l.psync l.csync
                0x13 => {
                    self.mac = self.mac.wrapping_add((r[ra!()] as i32 as i64).wrapping_mul(si!() as i32 as i64)); // l.maci
                    cy += 15;
                }
                0x1b => {
                    let ea = r[ra!()].wrapping_add(si!()); // l.lwa
                    if ea & 3 != 0 {
                        unaligned!('run, ea);
                    }
                    r[rd!()] = load!('run, ea, 4);
                    self.reserved = ea;
                }
                0x31 => {
                    let (a, b) = (r[ra!()], r[rb!()]);
                    let signed = (a as i32 as i64).wrapping_mul(b as i32 as i64);
                    self.mac = match insn & 0xf {
                        1 => self.mac.wrapping_add(signed),                                  // l.mac
                        2 => self.mac.wrapping_sub(signed),                                  // l.msb
                        3 => self.mac.wrapping_add((a as u64).wrapping_mul(b as u64) as i64), // l.macu
                        4 => self.mac.wrapping_sub((a as u64).wrapping_mul(b as u64) as i64), // l.msbu
                        _ => skipped!('run, insn),
                    };
                    cy += 15;
                }
                0x33 => {
                    let ea = r[ra!()].wrapping_add(sti!()); // l.swa
                    if ea & 3 != 0 {
                        unaligned!('run, ea);
                    }
                    f = self.reserved == ea;
                    if f {
                        let v = r[rb!()];
                        store!('run, ea, 4, v);
                    }
                    self.reserved = u32::MAX;
                }
                0x09 => {
                    npc = self.sprv[0x40]; // l.rfe: the return address is in SPR 0x40 (measured, irqtests)
                    // What it reads afterwards on the camera, seen at one point only: after an l.rfe outside an interrupt (re/bootrom-hidden.md).
                    // That it is so after every l.rfe is INFERRED.
                    self.sprv[0x40] = crate::stock::ROM_RESET;
                    cy += 3;
                    if self.stock.is_some() {
                        if let Some((saved, flags)) = self.stock_rfe(r) {
                            r = saved;
                            (f, c) = flags;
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
                        unaligned!('run, ea);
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
                        unaligned!('run, ea);
                    }
                    let a = load!('run, ea, 2);
                    r[rd!()] = if (insn >> 26) == 0x26 { a as u16 as i16 as i32 as u32 } else { a };
                }
                0x27 => {
                    let a = r[ra!()]; // l.addi
                    let i = si!();
                    let b = a.wrapping_add(i);
                    c = b < a;
                    ov = (!(a ^ i) & (a ^ b)) >> 31 != 0;
                    r[rd!()] = b;
                }
                0x28 => {
                    let a = r[ra!()]; // l.addic
                    let i = si!();
                    let b = a.wrapping_add(i).wrapping_add(c as u32);
                    c = if c { b <= a } else { b < a };
                    ov = (!(a ^ i) & (a ^ b)) >> 31 != 0;
                    r[rd!()] = b;
                }
                0x29 => r[rd!()] = r[ra!()] & ui!(),
                0x2a => r[rd!()] = r[ra!()] | ui!(),
                0x2b => r[rd!()] = r[ra!()] ^ si!(),
                0x2c => {
                    let wide = (r[ra!()] as i32 as i64) * (si!() as i32 as i64); // l.muli
                    ov = wide != wide as i32 as i64;
                    r[rd!()] = wide as u32;
                    cy += 15;
                }
                0x2d => {
                    sync!(); // l.mfspr
                    (self.f, self.cy, self.ov) = (f, c, ov); // SPR 0x18 shows them
                    let a = self.spr_read(r[ra!()] | ui!());
                    cy = self.cycles; // some registers take longer
                    r[rd!()] = a;
                    reborrow!();
                    if self.no_register {
                        // measured on the camera for registers 1 and 3: the read gives a fixed number, and vector 0x20 is taken at the next instruction
                        self.no_register = false;
                        r[0] = 0;
                        self.r = r;
                        self.pc = npc;
                        if self.exception(0x20, r[ra!()] | ui!(), "read of a register that faults") {
                            pc = self.pc;
                            continue 'run;
                        }
                        pc = npc;
                        break 'run;
                    }
                    if self.stop_reason != 0 {
                        r[0] = 0;
                        pc = npc;
                        break 'run;
                    }
                }
                0x2e => r[rd!()] = shift(insn >> 6, r[ra!()], insn & 31),
                0x2f => match compare(rd!() as u32, r[ra!()], si!()) {
                    Some(flag) => f = flag,
                    None => skipped!('run, insn),
                },
                0x30 => {
                    sync!(); // l.mtspr
                    if self.stock.is_some() {
                        self.r = r; // stock mode logs callers (flash writes)
                    }
                    code_line = u32::MAX; // it may invalidate the caches
                    self.spr_write(r[ra!()] | (((insn >> 10) & 0xf800) | (insn & 0x7ff)), r[rb!()]);
                    if r[ra!()] | (((insn >> 10) & 0xf800) | (insn & 0x7ff)) == 0x18 {
                        (f, c, ov) = (r[rb!()] & 0x200 != 0, r[rb!()] & 0x400 != 0, r[rb!()] & 0x800 != 0); // SPR 0x18 holds the flags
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
                        unaligned!('run, ea);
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
                        unaligned!('run, ea);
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
                            ov = (!(a ^ b) & (a ^ sum)) >> 31 != 0;
                            r[rd!()] = sum;
                        }
                        0x1 => {
                            let sum = a.wrapping_add(b).wrapping_add(c as u32);
                            c = if c { sum <= a } else { sum < a };
                            ov = (!(a ^ b) & (a ^ sum)) >> 31 != 0;
                            r[rd!()] = sum;
                        }
                        0x2 => {
                            c = a < b;
                            let difference = a.wrapping_sub(b);
                            ov = ((a ^ b) & (a ^ difference)) >> 31 != 0;
                            r[rd!()] = difference;
                        }
                        0x3 => r[rd!()] = a & b,
                        0x4 => r[rd!()] = a | b,
                        0x5 => r[rd!()] = a ^ b,
                        0x6 => {
                            let wide = (a as i32 as i64) * (b as i32 as i64); // l.mul
                            ov = wide != wide as i32 as i64;
                            r[rd!()] = wide as u32;
                            cy += 15;
                        }
                        0xb => {
                            r[rd!()] = a.wrapping_mul(b); // l.mulu
                            cy += 15;
                        }
                        0x7 | 0xc if (insn >> 8) & 3 == 3 => {
                            // l.muld l.muldu
                            self.mac = if insn & 0xf == 7 { (a as i32 as i64).wrapping_mul(b as i32 as i64) } else { (a as u64).wrapping_mul(b as u64) as i64 };
                            cy += 15;
                        }
                        0x8 => r[rd!()] = shift(insn >> 6, a, b & 31),
                        0x9 => {
                            cy += 15; // l.div
                            if b == 0 {
                                if self.log_once(4, pc) {
                                    sync!();
                                    elog!(self, "l.div by zero: result 0, as on the camera");
                                    reborrow!();
                                }
                                r[rd!()] = 0;
                                ov = true;
                            } else {
                                ov = a == 0x8000_0000 && b == u32::MAX;
                                r[rd!()] = (a as i32).wrapping_div(b as i32) as u32;
                            }
                        }
                        0xa => {
                            cy += 15; // l.divu
                            if b == 0 {
                                if self.log_once(4, pc) {
                                    sync!();
                                    elog!(self, "l.divu by zero: result 0, as on the camera");
                                    reborrow!();
                                }
                                r[rd!()] = 0;
                                ov = true;
                            } else {
                                ov = false;
                                r[rd!()] = a / b;
                            }
                        }
                        0xc => match (insn >> 6) & 0xf {
                            0 => r[rd!()] = a as u16 as i16 as i32 as u32,
                            1 => r[rd!()] = a as u8 as i8 as i32 as u32,
                            2 => r[rd!()] = a & 0xffff,
                            3 => r[rd!()] = a & 0xff,
                            _ => skipped!('run, insn),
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
                        _ => skipped!('run, insn),
                    }
                }
                0x39 => match compare(rd!() as u32, r[ra!()], r[rb!()]) {
                    Some(flag) => f = flag,
                    None => skipped!('run, insn),
                },
                _ => skipped!('run, insn),
            }
            r[0] = 0;
            pc = npc;
        }
        self.memory = (free, ready, loaded);
        sync!();
        self.r = r;
        self.f = f;
        self.cy = c;
        self.ov = ov;
    }
}
