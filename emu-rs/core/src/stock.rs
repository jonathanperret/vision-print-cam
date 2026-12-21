//! Stock-firmware mode: what is needed on top of soc.rs to run the camera's own firmware from its SPI flash image,
//! starting in the BootROM's SPI boot routine. Nothing here is used by the RAM launches (DOOM and the SDK images):
//! `Emu::stock` is `None` for them and soc.rs behaves exactly as before.
//!
//! Every behaviour is marked with where it comes from: "ROM"/"stock" = read from the code that uses the register
//! (dumps/bootrom.bin, re/mine.dis), "INVENTED" = a guess that merely lets the firmware proceed.
//!
//! State (2026-12-21): the boot logo, the main menu, key navigation and the live viewfinder work (with the bench's
//! `--sensors --dvp` camera and `--sd` card); see emu-rs/README.md "Stock firmware" for what does not.
use crate::{elog, Emu, Host, RUNNING};
use alloc::boxed::Box;
use alloc::vec;

/// The BootROM's SPI flash boot routine (0x1037bc: applies the register table at 0x10663c, which among others sets
/// SPI control 0x9000 = 0x01115005 as the SDK does, sets the sector size 1024?, then 0x1014c0 probes the flash and
/// hands the sector reader 0x101484 to the header loader 0x100478). Its siblings: 0x1037f8, the same on other
/// pins (0x9000 = 0x01115205), and 0x103834, the SD card. The ROM's reset code proper (0x100300, reached from
/// 0x104864) is not in the dump (its first 0x400 bytes read zero), so which of the three it tries first is not known.
pub const ROM_SPI_BOOT: u32 = 0x0010_37bc;
/// The stack the ROM's reset stub sets (0x104864).
pub const ROM_STACK: u32 = 0x0000_4f6c;
/// Where the SPI boot routine returns to if it finds nothing to boot: not a real address, the emulator stops there.
pub const BOOT_FAILED: u32 = 0xffff_fff0;

/// Interrupt lines 16, 23 and 27 are served only by the vector-0x50 dispatcher's table (0x0206a17c; the vector-0x80
/// table 0x0206a104 has the default stub 0x02026ffc for them, while the rotation-done handler 0x0202dde4, line 23, is
/// in the first only), and the stock code never writes the route register 0x4804 for them (only for line 7, 0x0203d374).
/// So the emulator routes them to vector 0x50 whatever 0x4804 says. Inferred from the two tables, not from hardware.
pub const STOCK_VECTOR_50_LINES: u32 = 1 << 16 | 1 << 23 | 1 << 27;

/// End of the on-chip memory modelled in stock mode.
pub const EXTRA_END: u32 = 0x0008_0000;

/// One of the four timers at 0x9800 + 0x10 n (control, count, period); see `stock_timer_*`.
#[derive(Default, Clone, Copy)]
pub struct Timer {
    /// Emulated time up to which `count` is up to date, and the part of a count step left over.
    last_ps: u64,
    rest_ps: u64,
    count: u32,
    pending: bool,
}

/// The sensor I2C controller at 0x9090.. and the one device on it (stock.rs `stock_i2c_command`).
pub struct I2c {
    first: bool,
    selected: bool,
    reading: bool,
    pointer_set: bool,
    pointer: u8,
    regs: [u8; 256],
}
impl Default for I2c {
    fn default() -> Self {
        I2c { first: false, selected: false, reading: false, pointer_set: false, pointer: 0, regs: [0; 256] }
    }
}

#[derive(Default)]
pub struct Stock {
    timers: [Timer; 4],
    /// Inside an interrupt handler: SPR 0x18 as it was on entry (restored by l.rfe).
    irq_saved_18: Option<u32>,
    /// The registers on interrupt entry (restored by l.rfe, all but r1).
    irq_saved_regs: [u32; 32],
    i2c: I2c,
    /// SD controller status bits as the emulator raises them (0x9880 bits 16, 17).
    sd_status: u32,
    /// When the panel's next tearing-effect pulse is due.
    next_te_ps: u64,
    /// Interrupts delivered, by line.
    pub irq_count: [u64; 32],
    /// Page program in progress: (flash address, bytes so far, caller r9 at its first data byte).
    program: Option<(u32, u32, u32)>,
    /// Bytes programmed and sectors erased since the start (all in the in-memory copy).
    pub programmed: u64,
    pub erased: u64,
}

impl<H: Host> Emu<H> {
    /// Cold start of the stock firmware: registers zero (INVENTED: the reset values are unknown), on-chip RAM zero,
    /// the PM chip as soc_init leaves it (a camera that has run before), PC in the BootROM's SPI boot routine.
    pub fn stock_reset(&mut self) {
        self.sprv.fill(0);
        self.sram.fill(0);
        self.rom_exec = true;
        self.stock = Some(Box::new(Stock::default()));
        // On-chip memory above the 64 KiB the RAM launches use: the application copies a 796-byte table to
        // 0x00066400 (0x02031f28, next to its set-up of the 0xc000 block). INVENTED: plain RAM up to 0x80000; what
        // really lives there (more SRAM, or a hardware table) is unknown.
        self.extra = alloc::vec![0u8; (EXTRA_END - crate::SRAM_SIZE) as usize];
        self.r = [0; 32];
        self.r[1] = ROM_STACK;
        self.r[9] = BOOT_FAILED;
        self.pc = ROM_SPI_BOOT;
        self.stop_reason = RUNNING;
    }
}

impl<H: Host> Emu<H> {
    /// Registers that stock mode answers itself; `None` = soc.rs handles the read as for RAM launches.
    pub(crate) fn stock_spr_read(&mut self, s: u32) -> Option<u32> {
        Some(match s {
            // PSRAM/DDR controller of the flash bootstrap (SRAM 0x17b8.., flash 0x19b8..): after 0xf800 = 1 it
            // polls 0xf860 until it reads 3. INVENTED: the controller is ready at once.
            0xf860 => 3,
            // What it then reads back from the memory chip (SRAM 0x1894..0x1b88): it accepts its first set-up when
            // 0xf844 & 0x1f == 13 (AP Memory's vendor code in a PSRAM's mode register) and 0xf848 & 0x18 == 8, and
            // prints "4MB pass"; with 16 it prints "8MB pass". INVENTED: the 4 MB answer, to match the 4 MiB of RAM
            // the emulator models; the chip actually fitted is unknown.
            0xf840 => 0,
            0xf844 => 13,
            0xf848 => 8,
            // Interrupt controller: the dispatchers 0x02027010 (vector 0x50) and 0x02026f30 (vector 0x80) read the
            // line to serve from 0x480c, bits 0..4 and 16..20, and ignore values above 29.
            0x480c => self.stock_irq_number(),
            0x90a0 => 0,
            // with a lab SD card (--sd) the card model of lab.rs answers instead (it sees the register first)
            0x9880..=0x98b4 if self.lab_has_sd() => return None,
            0x9880 => self.sprv[0x9880] | self.stock.as_ref().map_or(0, |st| st.sd_status),
            // the response register (0x0205c950 reads it after a command); INVENTED: 0 with no card
            0x989c => 0,
            0x98a8..=0x98b4 => self.sprv[s as usize],
            0x90a4 | 0x9098 => self.sprv[s as usize],
            0x9800..=0x983c if s & 0xc == 4 => {
                let n = ((s - 0x9800) >> 4) as usize;
                self.stock_timer_update(n);
                self.stock.as_ref().map_or(0, |st| st.timers[n].count)
            }
            _ => return None,
        })
    }
    /// Writes that stock mode handles itself; false = soc.rs handles them.
    pub(crate) fn stock_spr_write(&mut self, s: u32, v: u32) -> bool {
        if (0x9880..=0x989c).contains(&s) && self.lab_has_sd() {
            return false; // the lab SD card model takes the controller
        }
        match s {
            0x9800..=0x983c => {
                let n = ((s - 0x9800) >> 4) as usize;
                self.stock_timer_update(n);
                self.sprv[s as usize] = v;
                if s & 0xc == 4 {
                    if let Some(st) = &mut self.stock {
                        st.timers[n].count = v;
                        st.timers[n].rest_ps = 0;
                    }
                }
                true
            }
            0x98a8..=0x98b4 => {
                // timer n interrupt acknowledge: the handlers (0x02028f4c..) set bit 5 by read-modify-write
                let n = ((s - 0x98a8) >> 2) as usize;
                if v & 0x20 != 0 {
                    if let Some(st) = &mut self.stock {
                        st.timers[n].pending = false;
                    }
                }
                self.sprv[s as usize] = v & !0x20;
                true
            }
            0xa800 => {
                // LCD control. The stock driver starts every frame by setting bit 1 with a read-modify-write
                // (0x020307a0, also from its frame-done interrupt, 0x020308b8), so the bit cannot stay set as soc.rs
                // keeps it: INVENTED, it acts once and reads back as zero.
                self.sprv[0xa800] = v & !2;
                if self.log_once(32, v) {
                    elog!(self, "LCD control a800 = {:08x}", v);
                }
                if v & 1 == 0 {
                    self.dma_busy = false;
                }
                if v & 2 != 0 {
                    self.lcd_frame();
                }
                true
            }
            0xc828 | 0xc830 | 0xc818 | 0xc844 | 0xc854 => {
                // compositor plane addresses and mode: storage, logged once per value (stock-mode diagnostics)
                if self.log_once(33, s << 16 ^ v) && self.verbose > 0 {
                    elog!(self, "compositor {:04x} = {:08x}", s, v);
                }
                self.sprv[s as usize] = v;
                true
            }
            0x9884 => {
                // SD controller with no card in it. The stock command routine (0x0205c5a8) writes the command to
                // 0x9898, its argument to 0x989c, sets 0x9884 bit 17 (clears "done"), then writes the response type
                // (1..5) to 0x9884 and waits up to 200 ms (5 s the first time) for 0x9880 bit 17; 0x0205c96c then
                // treats 0x9880 bit 16 as "no valid response". INVENTED: every command completes at once with
                // bits 16 and 19 set, i.e. nothing answers; bit 19 is the command timeout / no-reply bit
                // (appotech-sdk/research/sd.md: "command timeout is bit 19, physically observed"; the SDK's
                // src/sd.c tests it). Data transfers are not modelled.
                self.sprv[0x9884] = v;
                if let Some(st) = &mut self.stock {
                    if v & 0x2_0000 != 0 {
                        st.sd_status = 0;
                    }
                    if (1..=5).contains(&(v & 7)) && v & 0x2_0000 == 0 {
                        st.sd_status = 0xb_0000;
                    }
                }
                if self.log_once(34, self.sprv[0x9898] & 0x3f) {
                    elog!(self, "SD command {} (argument {:08x}): no card, no response", self.sprv[0x9898] & 0x3f, self.sprv[0x989c]);
                }
                true
            }
            0x9880 | 0x9888..=0x989c => {
                self.sprv[s as usize] = v; // SD controller set-up: storage
                true
            }
            0x8900 | 0x8910 | 0x8920 => {
                // memory-to-memory DMA channel control: 8 clears "done" (bit 1), 1 enables (0x020278ac..)
                let mut c = v & !0xa;
                if v & 8 == 0 {
                    c |= self.sprv[s as usize] & 2;
                }
                self.sprv[s as usize] = c;
                true
            }
            0x8904 | 0x8908 | 0x8914 | 0x8918 | 0x8924 | 0x8928 => {
                self.sprv[s as usize] = v;
                true
            }
            0x890c | 0x891c | 0x892c => {
                self.sprv[s as usize] = v;
                self.stock_dma_copy(s - 0xc);
                true
            }
            0x898c => {
                // rotation engine control; bit 31 starts a job (0x0202dd60) and reads as "busy" (0x0202dc0c)
                self.sprv[0x898c] = v & 0x7fff_ffff;
                if self.log_once(37, v) {
                    elog!(self, "rotation engine control 898c = {:08x}", v);
                }
                if v & 0x8000_0000 != 0 {
                    self.stock_rotate();
                }
                true
            }
            0x89a8 => {
                // rotation engine status: bit 0 = job done, cleared by writing 1 (0x0202de08)
                if v & 1 != 0 {
                    self.sprv[0x89a8] &= !1;
                }
                true
            }
            0x8990..=0x89a4 => {
                self.sprv[s as usize] = v;
                true
            }
            0x90a0 if self.lab_has_sensors() => false, // --sensors: lab.rs's two sensors take the bus
            0x90a0 => {
                self.stock_i2c_command(v);
                true
            }
            0xc000 => {
                // JPEG decoder control. Stock mode (like the SDK, src/jpeg.c) arms it with 0x60000023 and starts a
                // decode by setting bit 6 (the 0x2032254 / 0x203228c sequences); bit 7 or zero resets it.
                let old = self.sprv[0xc000];
                self.sprv[0xc000] = v;
                if v == 0 || v & 0x80 != 0 {
                    self.sprv[0xc040] = 0;
                } else if v & 0x2000_0060 == 0x2000_0060 && old & 0x40 == 0 {
                    self.stock_jpeg_start();
                }
                true
            }
            0xc040 => true, // status: only the model writes it
            0x9090 | 0x9094 | 0x909c => {
                self.sprv[s as usize] = v; // I2C divider, enable, data out: storage
                true
            }
            0x914c => {
                // DAC events and start. The stock driver writes 7 to stop (0x0202be10), sets bit 3 by
                // read-modify-write to start (0x0202bde8) and acknowledges event n by setting bit n (0x0202bb10..).
                // So the bits act once and do not stay set (INVENTED: as the SDK's notes say, "readback is not a
                // run flag"). 7 and 8 keep the meaning soc.rs gives them; 1, 2, 4 alone clear that event.
                self.sprv[0x914c] = 0;
                if v & 7 == 7 || v & 8 != 0 {
                    self.spr_write_plain_dac(v & 0xf);
                    if v & 8 != 0 && self.a_playing {
                        // INVENTED event model: bit 1 = the queue has room for the next block (the player's callback
                        // 0x02042c5c answers event 2 by queueing its next block, 0x02042d2c), bit 2 = finished
                        // (the SDK's notes); bit 0 is never raised.
                        self.a_status |= 2;
                    }
                } else {
                    self.a_status &= !(v & 7);
                }
                true
            }
            _ => false,
        }
    }

    /// The sensor I2C controller, as the stock transfer code (0x0202b68c..0x0202b7d4) uses it: 0x90a0 = command
    /// (0x80 start, 0x40 stop and wait, 0x10 send 0x909c, 0x20 receive into 0x9098, 0x28 receive without
    /// acknowledge, bit 0 clears "done"), 0x90a4 = status (bit 0 done, bit 7 no acknowledge). The meanings are a
    /// guess that fits that code, the same guess as the bench model in lab.rs (VPCEMU_I2C). Command bits read back as zero.
    /// The device: the image sensor the real camera answers with (AGENTS.md: ID 0x39 at 0x42/0x43, logs of
    /// 2026-12-20). Its ID register is 0x01 (sensor table at flash 0x7ec54, re/sensor/notes.md); INVENTED: it
    /// otherwise keeps what is written to it, 8-bit register addresses, and nothing else answers.
    fn stock_i2c_command(&mut self, v: u32) {
        let mut status = self.sprv[0x90a4];
        let out = (self.sprv[0x909c] & 255) as u8;
        let st = match &mut self.stock {
            Some(st) => st,
            None => return,
        };
        let i2c = &mut st.i2c;
        if v & 1 != 0 {
            status &= !1;
        }
        if v & 0x80 != 0 {
            i2c.first = true;
            i2c.selected = false;
        } else if v & 0x40 != 0 {
            i2c.selected = false;
            status = (status | 1) & !0x80;
        } else if v & 0x10 != 0 {
            let ack;
            if i2c.first {
                i2c.first = false;
                i2c.selected = out & 0xfe == 0x42;
                i2c.reading = out & 1 != 0;
                i2c.pointer_set = false;
                ack = i2c.selected;
            } else if i2c.selected && !i2c.reading {
                if !i2c.pointer_set {
                    i2c.pointer = out;
                    i2c.pointer_set = true;
                } else {
                    i2c.regs[i2c.pointer as usize] = out;
                    i2c.pointer = i2c.pointer.wrapping_add(1);
                }
                ack = true;
            } else {
                ack = false;
            }
            status = (status & !0x80) | if ack { 0 } else { 0x80 } | 1;
        } else if v & 0x20 != 0 {
            let byte = if i2c.selected && i2c.reading {
                let b = if i2c.pointer == 0x01 { 0x39 } else { i2c.regs[i2c.pointer as usize] };
                i2c.pointer = i2c.pointer.wrapping_add(1);
                b
            } else {
                0xff
            };
            self.sprv[0x9098] = byte as u32;
            status = (status & !0x80) | 1 | if v & 8 != 0 { 0x80 } else { 0 };
        }
        self.sprv[0x90a4] = status;
    }

    /// The three memory-to-memory DMA channels at 0x8900, 0x8910, 0x8920, as the stock memcpy routines use them
    /// (0x02027834, 0x02027954, 0x020278f4, 0x020279f8): source at +4, destination at +8, length - 1 at +c, then
    /// they poll control bit 1 and acknowledge with bit 3. The routines flush the source from the cache and
    /// invalidate the destination around channel 0, so +4 is the source. INVENTED: the length write starts the
    /// copy, which completes at once, byte by byte.
    fn stock_dma_copy(&mut self, base: u32) {
        let b = base as usize;
        let (src, dst, n) = (self.sprv[b + 1], self.sprv[b + 2], self.sprv[b + 3].wrapping_add(1));
        if self.verbose > 0 && self.log_once(39, dst >> 12) {
            elog!(self, "DMA {:04x}: {} bytes {:08x} -> {:08x}", base, n, src, dst);
        }
        let data = self.mem(src, n).map(|m| m.to_vec());
        match (data, self.mem_mut(dst, n)) {
            (Some(data), Some(out)) => out.copy_from_slice(&data),
            _ => {
                if self.log_once(36, base) {
                    elog!(self, "DMA {:04x}: copy of {} bytes from {:08x} to {:08x} outside memory: ignored", base, n, src, dst);
                }
            }
        }
        self.sprv[b] |= 2;
    }

    /// The rotation engine at 0x8980.. as the stock driver sets it up (0x0202dc8c): 0x89a0 = (h-1) << 16 | (w-1)
    /// of the source (0x00ef013f: 320 x 240), 0x8990/0x8994 = source Y and VU planes, 0x8998/0x899c = destination
    /// Y and VU planes, 0x89a4 = destination pitch / 4 << 16 | source pitch / 4 (0x00400050: 256 and 320), then
    /// 0x898c bit 31. The compositor shows 240 x 320 with pitch 256 (0xc810, 0xc82c), so the engine turns a
    /// landscape 320 x 240 NV21 picture into the portrait one the panel takes. INVENTED: the direction (a quarter
    /// turn chosen so that the picture is upright with the panel as the emulator shows it), that it completes at
    /// once, and the meaning of 0x898c's low bits (ignored).
    fn stock_rotate(&mut self) {
        let size = self.sprv[0x89a0];
        let (w, h) = ((size & 0xffff) + 1, (size >> 16) + 1);
        let pitches = self.sprv[0x89a4];
        let (sp, dp) = ((pitches & 0xffff) * 4, (pitches >> 16) * 4);
        if self.verbose > 1 {
            elog!(self, "rotation job: {}x{} src pitch {} dst pitch {}, Y {:08x} -> {:08x}, VU {:08x} -> {:08x}, control {:08x}", w, h, sp, dp, self.sprv[0x8990], self.sprv[0x8998], self.sprv[0x8994], self.sprv[0x899c], self.sprv[0x898c]);
        }
        let (sy, suv, dy, duv) = (self.sprv[0x8990], self.sprv[0x8994], self.sprv[0x8998], self.sprv[0x899c]);
        if w > 1024 || h > 1024 || sp < w || dp < h {
            if self.log_once(38, size) {
                elog!(self, "rotation engine: {}x{} with pitches {}/{} not understood: ignored", w, h, sp, dp);
            }
            self.sprv[0x89a8] |= 1;
            return;
        }
        let src_y = self.mem(sy, sp * h).map(|m| m.to_vec());
        let src_uv = self.mem(suv, sp * (h / 2)).map(|m| m.to_vec());
        if let Some(src) = src_y {
            if let Some(out) = self.mem_mut(dy, dp * w) {
                for y in 0..h as usize {
                    for x in 0..w as usize {
                        // destination column = source row, destination row = w-1 - source column
                        out[(w as usize - 1 - x) * dp as usize + y] = src[y * sp as usize + x];
                    }
                }
            }
        }
        if let Some(src) = src_uv {
            if let Some(out) = self.mem_mut(duv, dp * (w / 2)) {
                for y in 0..(h / 2) as usize {
                    for x in 0..(w / 2) as usize {
                        let o = (w as usize / 2 - 1 - x) * dp as usize + 2 * y;
                        let i = y * sp as usize + 2 * x;
                        out[o] = src[i];
                        out[o + 1] = src[i + 1];
                    }
                }
            }
        }
        self.sprv[0x89a8] |= 1;
    }

    /// soc.rs's handling of a DAC command (7 stop, 8 start) without the stock-mode intercept.
    fn spr_write_plain_dac(&mut self, v: u32) {
        let stock = self.stock.take();
        self.spr_write(0x914c, if v & 8 != 0 { 8 } else { 7 });
        self.stock = stock;
        self.sprv[0x914c] = 0;
    }

    // ---- timers 0..3 at 0x9800 + 0x10 n: control, count, period. Read from the stock driver (0x020290a0): control =
    // shift << 11 | 9, period = 144 MHz / rate >> shift - 1, interrupt line n, acknowledged at 0x98a8 + 4 n bit 5.
    // So bit 0 runs the timer and bits 11..13 divide the CPU clock by 2^shift. The flash bootstrap (SRAM 0x830) and
    // the SDK write 0x700 | ..., which the C emulator models as a 32768 Hz count: INVENTED, bits 8..10 = 7 select
    // that reference instead of the CPU clock. The count wraps to 0 after reaching the period, raising the line.
    fn stock_timer_update(&mut self, n: usize) {
        let now = self.now_ps();
        let base = 0x9800 + 0x10 * n;
        let (ctl, period) = (self.sprv[base], self.sprv[base + 8]);
        let step_ps = if (ctl >> 8) & 7 == 7 { crate::TICK_PS } else { (self.period_ps as u64) << ((ctl >> 11) & 7) };
        let st = match &mut self.stock {
            Some(st) => st,
            None => return,
        };
        let t = &mut st.timers[n];
        let elapsed = now.saturating_sub(t.last_ps);
        t.last_ps = now;
        if ctl & 1 == 0 || step_ps == 0 {
            return;
        }
        let total = t.rest_ps + elapsed;
        let steps = total / step_ps;
        t.rest_ps = total % step_ps;
        let modulus = period as u64 + 1;
        let c = t.count as u64 + steps;
        if c > period as u64 {
            t.pending = true;
            t.count = (c % modulus) as u32;
        } else {
            t.count = c as u32;
        }
    }

    /// Interrupt lines as levels, bit n = line n (the dispatch tables at 0x0206a104/0x0206a17c name the handlers:
    /// 0..3 timers, 4 LCD, 6 DAC, 7 GPIO edges, 15 USB, ...). Only the timers and the DAC are modelled.
    fn stock_irq_lines(&mut self) -> u32 {
        for n in 0..4 {
            self.stock_timer_update(n);
        }
        let mut lines = 0;
        if let Some(st) = &self.stock {
            for (n, t) in st.timers.iter().enumerate() {
                if t.pending {
                    lines |= 1 << n;
                }
            }
        }
        if self.a_status & 7 != 0 {
            lines |= 1 << 6;
        }
        // Capture block (0xb000..): the handler 0x0202efa8 (vector table entry 14) serves the event bits 0..9 of 0xb00c
        // (acknowledged by writing the bit back) and 0xb00c bit 15. Wired from reading the handler; only the bench's
        // capture model (--dvp) ever raises the bits: INVENTED events, see lab.rs.
        if self.lab_has_dvp() && self.sprv[0xb00c] & 0x83ff != 0 {
            lines |= 1 << 14;
        }
        if self.sprv[0x89a8] & 1 != 0 {
            lines |= 1 << 23; // rotation engine done (handler 0x0202dde4)
        }
        // LCD (the handler 0x020307d8 serves 0xa804 bits 0..3 and 7; soc.rs sets bit 3 when a frame is sent).
        // Bit 4 is the panel's tearing-effect pulse, served when 0xa804 bit 20 enables it (0x020308f0); the stock
        // firmware starts each frame from it (callback 0x02033a60, set up at 0x02034d70 when the panel record at
        // flash 0x7e600 asks for TE mode). INVENTED: a pulse every 1/60 s.
        self.lcd_poll();
        let now = self.now_ps();
        if let Some(st) = &mut self.stock {
            if now >= st.next_te_ps {
                st.next_te_ps = now + 19_042_969_000; // 624/32768 s
                self.lcd_flags |= 0x10;
            }
        }
        if self.lcd_flags & 0x8f != 0 || (self.lcd_flags & 0x10 != 0 && self.sprv[0xa804] & 0x10_0000 != 0) {
            lines |= 1 << 4;
        }
        lines
    }
    /// 0x480c: the lowest pending enabled line routed to vector 0x50 (0x4804 bit set) in bits 0..4, the one routed
    /// to vector 0x80 in bits 16..20; 31 when there is none (INVENTED encoding of "none", which the dispatchers skip).
    fn stock_irq_number(&mut self) -> u32 {
        let pending = self.stock_irq_lines() & self.sprv[0x4800];
        let route = self.sprv[0x4804] | STOCK_VECTOR_50_LINES;
        let first = |m: u32| if m == 0 { 31 } else { m.trailing_zeros() };
        first(pending & route) | first(pending & !route) << 16
    }

    /// Called after every emulated millisecond: delivers one pending interrupt if the CPU accepts it. Interrupts are
    /// thus taken only at millisecond boundaries (INVENTED granularity). SPR 0x18 bit 1 enables the lines routed to
    /// vector 0x50 and bit 2 those routed to 0x80 (the stock code sets and clears exactly these two bits around its
    /// critical sections, 0x02027a84 and 0x02027b80). On entry EPCR = the next instruction, ESR = SR, and both bits
    /// are cleared until l.rfe (INVENTED, as an OpenRISC clears IEE/TEE; the handlers do not touch 0x18).
    pub(crate) fn stock_service(&mut self) {
        if self.stop_reason != RUNNING || self.stock.as_ref().map_or(true, |st| st.irq_saved_18.is_some()) {
            return;
        }
        let pending = self.stock_irq_lines() & self.sprv[0x4800];
        if pending == 0 {
            return;
        }
        let route = self.sprv[0x4804] | STOCK_VECTOR_50_LINES;
        let sr = self.sprv[0x18];
        let (vector, line) = if pending & route != 0 && sr & 2 != 0 {
            (0x50, (pending & route).trailing_zeros())
        } else if pending & !route != 0 && sr & 4 != 0 {
            (0x80, (pending & !route).trailing_zeros())
        } else {
            return;
        };
        if let Some(st) = &mut self.stock {
            st.irq_saved_18 = Some(sr);
            st.irq_saved_regs = self.r;
            st.irq_count[line as usize] += 1;
        }
        if self.log_once(31, line) {
            elog!(self, "first interrupt on line {} (vector 0x{:02x})", line, vector);
        }
        self.sprv[0x20] = self.pc;
        self.sprv[0x40] = self.sprv[0x11];
        self.sprv[0x18] = sr & !6;
        self.pc = vector;
    }
    /// l.rfe in stock mode: the end of an interrupt handler gives back SPR 0x18 and the registers saved on entry.
    /// INVENTED register shadowing: the handler at vector 0x80 (SRAM 0x2a4) saves only r9, EPCR and ESR before
    /// calling C code (0x02026f30) that uses r3..r8 and r11..r13 freely, in a 136-byte frame, room for 34 words.
    /// So the hardware must keep the interrupted code's registers somewhere; the emulator keeps a copy. The
    /// handler at 0x50 saves everything itself, so the copy changes nothing there.
    pub(crate) fn stock_rfe(&mut self) -> Option<[u32; 32]> {
        let st = self.stock.as_mut()?;
        let saved = st.irq_saved_18.take()?;
        self.sprv[0x18] = (self.sprv[0x18] & !6) | (saved & 6);
        Some(st.irq_saved_regs)
    }
}

// ---- SPI flash writes. The stock firmware programs and erases its own flash (re/mine.dis: write enable sent from
// 0x02037018, page program 0x02037210/0x02037290, 4K and 64K erase 0x0203732c, chip erase 0x020373fc; the settings
// block at 0x020030ac). soc.rs already applies 02 and 20 to the in-memory copy; stock mode adds d8 and c7/60 and logs
// every program and erase with the address and the caller (r9 of the SPI byte routine). Nothing is ever written back
// to the dump file.
impl<H: Host> Emu<H> {
    pub(crate) fn stock_flash_erase(&mut self, n: u32, out: u32) {
        use crate::FLASH_SIZE;
        let command = self.flash_command;
        let (start, size) = if command == 0xd8 {
            if n <= 3 {
                self.flash_address = self.flash_address << 8 | out;
            }
            if n != 3 {
                return;
            }
            (self.flash_address % FLASH_SIZE & !0xffff, 0x10000)
        } else {
            if n != 1 {
                return;
            }
            (0, FLASH_SIZE)
        };
        if !self.flash_wel {
            elog!(self, "SPI flash erase {:02x} without write enable: ignored", command);
            return;
        }
        let caller = self.r[9];
        let flash = self.flash.get_or_insert_with(|| alloc::vec![0xffu8; FLASH_SIZE as usize]);
        flash[start as usize..(start + size) as usize].fill(0xff);
        if let Some(st) = &mut self.stock {
            st.erased += size as u64;
        }
        elog!(self, "SPI flash erase {:02x}: {:06x}..{:06x} (memory copy only), caller r9={:08x}", command, start, start + size, caller);
    }
    pub(crate) fn stock_flash_program_start(&mut self) {
        let a = self.flash_address;
        let caller = self.r[9];
        if let Some(st) = &mut self.stock {
            st.program = Some((a, 0, caller));
        }
    }
    pub(crate) fn stock_flash_deselect(&mut self) {
        // the command's byte count includes the 4 command and address bytes
        let count = self.flash_count;
        let wel = self.flash_wel;
        let p = self.stock.as_mut().and_then(|st| st.program.take());
        if let Some((a, _, caller)) = p {
            let bytes = count.saturating_sub(4);
            if let Some(st) = &mut self.stock {
                st.programmed += bytes as u64;
            }
            elog!(self, "SPI flash program: {} bytes at {:06x}{} (memory copy only), caller r9={:08x}", bytes, a,
                if wel { "" } else { " IGNORED, no write enable" }, caller);
        }
    }
}

// ---- compositor extras used by the stock firmware (its driver: 0x0202e228..0x0202ee84)
impl<H: Host> Emu<H> {
    /// One output row of the compositor after the main (YUV) plane: the two 8-bit palette layers, then the
    /// LCD packing word's bit 31.
    ///
    /// Read from the driver: 0xc818 bit 1 + n enables layer n (0x0202ea8c); layer 0 has its size at 0xc83c
    /// ((h-1) << 16 | (w-1)), its position at 0xc840 (y << 16 | x, signed halves), its buffer at 0xc844 and its
    /// length at 0xc848; layer 1 the same at 0xc84c..0xc858 (0x0202eaf8..0x0202ec8c). The driver copies a 1024-byte
    /// palette to 0x00050000 for layer 0 and 0x000507de for layer 1 (0x0202eba0), and the firmware's palettes hold
    /// RGB565 in the low half-word and 0x1f or 0 in byte 2 (seen in memory). INVENTED: byte 2 is a 5-bit opacity
    /// mixed linearly with the plane below, a byte per pixel, no scaling, and 0xc85c (per-layer mode bits) ignored.
    ///
    /// 0xa85c bit 31: the stock firmware sets it (0x82100008) and keeps the panel's inversion on (its panel table
    /// ends with 0x21), and the owner saw true colours with the stock firmware, inverted ones from bytes sent with
    /// the same table. So the emulator takes bit 31 as inverting every pixel on its way to the panel (an inference;
    /// AGENTS.md lists it as a possibility).
    pub(crate) fn stock_overlay(&mut self, y: usize, line: &mut [u16]) {
        let mode = self.sprv[0xc818];
        for layer in 0..2usize {
            if mode & (2 << layer) == 0 {
                continue;
            }
            let base = 0xc83c + 0x10 * layer;
            let (size, pos, buf) = (self.sprv[base], self.sprv[base + 4], self.sprv[base + 8]);
            let (lw, lh) = ((size & 0xffff) as usize + 1, (size >> 16) as usize + 1);
            let (lx, ly) = ((pos & 0xffff) as i16 as isize, (pos >> 16) as i16 as isize);
            let row = y as isize - ly;
            if row < 0 || row as usize >= lh {
                continue;
            }
            let palette = if layer == 0 { 0x0005_0000 } else { 0x0005_07de };
            let src = match self.mem(buf.wrapping_add((row as usize * lw) as u32), lw as u32) {
                Some(m) => m,
                None => continue,
            };
            let pal = match self.mem(palette, 1024) {
                Some(m) => m,
                None => continue,
            };
            for (i, &index) in src.iter().enumerate() {
                let x = lx + i as isize;
                if x < 0 || x as usize >= line.len() {
                    continue;
                }
                let e = &pal[index as usize * 4..index as usize * 4 + 4];
                let alpha = (e[2] & 0x1f) as u32;
                if alpha == 0 {
                    continue;
                }
                let top = u16::from_le_bytes([e[0], e[1]]) as u32;
                let px = &mut line[x as usize];
                if alpha >= 31 {
                    *px = top as u16;
                } else {
                    let below = *px as u32;
                    let mix = |shift: u32, mask: u32| {
                        let (a, b) = ((top >> shift) & mask, (below >> shift) & mask);
                        ((a * alpha + b * (31 - alpha)) / 31) << shift
                    };
                    *px = (mix(11, 31) | mix(5, 63) | mix(0, 31)) as u16;
                }
            }
        }
        if self.sprv[0xa85c] & 0x8000_0000 != 0 {
            for px in line.iter_mut() {
                *px = !*px;
            }
        }
    }
}

impl<H: Host> Emu<H> {
    /// The interrupt enable mask (0x4800).
    pub fn stock_irq_enabled(&self) -> u32 {
        self.sprv[0x4800]
    }
    /// Stock mode: interrupts delivered so far, by line (empty otherwise).
    pub fn stock_irq_counts(&self) -> alloc::vec::Vec<(usize, u64)> {
        match &self.stock {
            Some(st) => st.irq_count.iter().enumerate().filter(|(_, &n)| n != 0).map(|(i, &n)| (i, n)).collect(),
            None => alloc::vec::Vec::new(),
        }
    }
}

// ---- the hardware JPEG decoder (SPRs 0xc000..0xc148; the SDK's reading in appotech-sdk/research/jpeg.md, src/jpeg.c)
impl<H: Host> Emu<H> {
    /// Decode job armed in the registers, done at once: reads the entropy data at 0xc020 (+ bit offset 0xc02c), the
    /// tables the driver copied to 0x66400, and writes NV21 (Y at 0xc010, interleaved V, U at 0xc014) scaled to the size
    /// in 0xc078. Completion = 0xc040 bit 6, the bit both the SDK's poll and the stock poll (0x0203297c, 0x02032b28)
    /// test. INVENTED: that it completes at once; the scaler is a box average (the real one has the 16.16 ratios of
    /// 0xc07c/0xc080 and a horizontal pre-scaler); unknown: what the real block does at the picture's edges.
    fn stock_jpeg_start(&mut self) {
        let (ctl, c04c) = (self.sprv[0xc000], self.sprv[0xc04c]);
        let size = self.sprv[0xc00c];
        let (sw, sh) = ((size >> 16) as usize, (size & 0xffff) as usize);
        let osize = self.sprv[0xc078];
        let (ow, oh) = (((osize >> 16) as usize).max(1), ((osize & 0xffff) as usize).max(1));
        let (yo, vuo) = (self.sprv[0xc010], self.sprv[0xc014]);
        let entropy = self.sprv[0xc020];
        let bitoff = self.sprv[0xc02c];
        let restart = self.sprv[0xc034] as usize;
        let sel = |s: u32| (((c04c >> s) & 1) as usize, ((c04c >> (s + 2)) & 1) as usize, ((c04c >> (s + 3)) & 1) as usize);
        let tables = match self.mem(0x66400, 796) {
            Some(t) => t.to_vec(),
            None => return,
        };
        // the stream's length is not in any register: give the decoder what is left of the memory area it sits in
        let start = entropy.wrapping_add(bitoff / 8);
        let avail = (crate::DDR_BASE + crate::DDR_SIZE).saturating_sub(start).min(1 << 20);
        let data = match self.mem(start, avail) {
            Some(d) => d.to_vec(),
            None => {
                elog!(self, "JPEG decode: entropy data at {:08x} is not in RAM: ignored", entropy);
                return;
            }
        };
        let job = crate::jpeg::Job { data: &data, bit: bitoff & 7, width: sw, height: sh, s422: ctl & 0x10000 != 0, restart, tables: &tables, select: [sel(6), sel(16), sel(26)] };
        let pic = match crate::jpeg::decode(&job) {
            Some(p) => p,
            None => {
                elog!(self, "JPEG decode: {}x{} not decodable: ignored", sw, sh);
                return;
            }
        };
        // output pitch: Y is followed by VU in the SDK, so the gap says it; else the SDK's rule
        let pitch = if vuo > yo && (vuo - yo) as usize % oh == 0 { (vuo - yo) as usize / oh } else { (ow + 31) & !31 };
        if self.verbose > 0 {
            elog!(self, "JPEG decode: {}x{} ({}) -> {}x{} pitch {}, Y {:08x} VU {:08x}, entropy {:08x}+{} bits", sw, sh, if job.s422 { "4:2:2" } else { "4:2:0" }, ow, oh, pitch, yo, vuo, entropy, bitoff);
        }
        let (cw, ch) = ((sw + 1) / 2, (sh + 1) / 2);
        let mut yv = vec![0u8; pitch * oh];
        // box average of the source pixels each output pixel covers
        for y in 0..oh {
            let (y0, y1) = (y * sh / oh, ((y + 1) * sh / oh).max(y * sh / oh + 1).min(sh));
            for x in 0..ow.min(pitch) {
                let (x0, x1) = (x * sw / ow, ((x + 1) * sw / ow).max(x * sw / ow + 1).min(sw));
                let (mut sum, mut n) = (0u32, 0u32);
                for yy in y0..y1 {
                    for xx in x0..x1 {
                        sum += pic.y[yy * pic.y_pitch + xx] as u32;
                        n += 1;
                    }
                }
                yv[y * pitch + x] = ((sum + n / 2) / n.max(1)) as u8;
            }
        }
        // chroma in NV21 order (V, U), 4:2:0: a 4:2:2 source is averaged over row pairs
        let rows_per = if job.s422 { 2 } else { 1 }; // source chroma rows per 4:2:0 chroma row
        let mut vu = vec![128u8; pitch * (oh / 2)];
        for y in 0..oh / 2 {
            let (y0, y1) = (y * ch / (oh / 2), ((y + 1) * ch / (oh / 2)).max(y * ch / (oh / 2) + 1).min(ch));
            for x in 0..(ow / 2).min(pitch / 2) {
                let (x0, x1) = (x * cw / (ow / 2), ((x + 1) * cw / (ow / 2)).max(x * cw / (ow / 2) + 1).min(cw));
                let (mut sv, mut su, mut n) = (0u32, 0u32, 0u32);
                for yy in y0 * rows_per..(y1 * rows_per).min(pic.c_rows) {
                    for xx in x0..x1 {
                        su += pic.cb[yy * pic.c_pitch + xx] as u32;
                        sv += pic.cr[yy * pic.c_pitch + xx] as u32;
                        n += 1;
                    }
                }
                let n = n.max(1);
                vu[y * pitch + 2 * x] = ((sv + n / 2) / n) as u8;
                vu[y * pitch + 2 * x + 1] = ((su + n / 2) / n) as u8;
            }
        }
        if let Some(m) = self.mem_mut(yo, (pitch * oh) as u32) {
            m.copy_from_slice(&yv);
        }
        if let Some(m) = self.mem_mut(vuo, (pitch * (oh / 2)) as u32) {
            m.copy_from_slice(&vu);
        }
        self.sprv[0xc040] = 0x40;
    }
}
