//! Stock-firmware mode: what is needed on top of soc.rs to run the camera's own firmware from its SPI flash image,
//! from the CPU's reset, through the BootROM. Nothing here is used by the RAM launches (DOOM and the SDK images):
//! `Emu::stock` is `None` for them and soc.rs behaves exactly as before.
//!
//! Every behaviour is marked with where it comes from: "ROM"/"stock" = read from the code that uses the register
//! (dumps/bootrom.bin, re/stock-211646.dis), "INVENTED" = a guess that merely lets the firmware proceed.
//!
//! State (2026-12-21): the boot logo, the main menu, key navigation and the live viewfinder work (with the bench's
//! `--sensors --dvp` camera and `--sd` card); see emu/README.md "Stock firmware" for what does not.
use crate::{elog, Emu, Host, RUNNING};
use alloc::boxed::Box;
use alloc::vec::Vec;

/// Where the CPU starts after a reset: the third entry of the BootROM's table, `l.j 0x104864`, which sets the stack and goes to [`ROM_START`].
/// INFERRED: with bit 14 of SPR 0x18 clear the exceptions go to the BootROM (re/interrupts.md), and 0x10 is the place of the reset, where the
/// BootROM's own loaders enter what they put at address 0.
pub const ROM_RESET: u32 = 0x0010_0010;
/// The start-up, in the hidden first KiB (hidden.rs), and the call of a start-up source in its loop, with r2 = the source's entry in the table.
pub const ROM_START: u32 = 0x0010_0300;
pub const ROM_TRY: u32 = 0x0010_0460;
/// The table of the nine start-up sources, 16 bytes each, tried from the last to the first.
const ROM_SOURCES: u32 = 0x0010_6234;
const SOURCES: [&str; 9] = ["the USB loader", "the SD card", "the flash on other pins", "the flash", "the flash", "the serial port",
    "the second SPI port", "the second SPI port", "the clocked port"];
/// The start-up source for a card (table at 0x10670c: the pins of the camera's card slot), for [`Emu::start_at_card`].
const ROM_SD_BOOT: u32 = 0x0010_3834;
/// The stack the ROM's reset stub sets (0x104864).
const ROM_STACK: u32 = 0x0000_4f6c;
/// Where the card's routine returns to if there is nothing to start, when it is not called from the loop: not a real address, the emulator stops there.
const BOOT_FAILED: u32 = 0xffff_fff0;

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

/// What the CPU was doing when a handler started: SPR 0x18, the registers, the compare flag and the carry (given back by l.rfe).
struct Entry {
    vector: u32,
    sr18: u32,
    regs: [u32; 32],
    flags: (bool, bool),
}
#[derive(Default)]
pub struct Stock {
    /// When selector 0 (SPR 0x8868 bit 5), the image sensors' supply, was switched on.
    pub(crate) selector0_at: f64,
    timers: [Timer; 4],
    /// Interrupt handlers running, the innermost last: at most one of each vector.
    entries: Vec<Entry>,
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

impl Stock {
    pub(crate) fn last_te_ps(&self) -> u64 {
        self.next_te_ps.saturating_sub(624 * crate::TICK_PS)
    }
}

impl<H: Host> Emu<H> {
    /// Power-on: the CPU at its reset address, in the BootROM, which looks for something to start (the flash, the flash on other pins, the card)
    /// and ends in its USB loader. Registers zero (INVENTED: most reset values are unknown), on-chip RAM zero,
    /// the PM chip as after a power-off (0x40 = 02, 0x44 = 10: re/soc/spi-boot-recovery.md; the bits the stock firmware sets
    /// at its start, 0x54 bit 5, 0x58 bit 3 and 0x5a bit 3, clear: INFERRED). The CPU's clock then is INVENTED: 96 MHz, whatever the BootROM
    /// does to 0x8848 and 0x8850.
    pub fn stock_reset(&mut self) {
        self.sprv.fill(0);
        // Read on the camera from a program in RAM (re/bootrom-hidden.md): the start-up then takes the pins PA2, PA3 for 0, which leaves out the
        // sources 9 to 6. The BootROM clears bit 15 of 0x8878 itself: what it is before that is not known, but 0x8808 = 0 gives the same.
        self.sprv[0x8878] = 0x7fff;
        for (a, b) in self.lab_options().map(|o| o.spr.clone()).unwrap_or_default() {
            self.sprv[a as usize] = b; // --spr: what a register holds at power-on is mostly not known
        }
        self.sram.fill(0);
        (self.pm[0x40], self.pm[0x44]) = (0x02, 0x10);
        self.pm[0x54] &= !0x20;
        self.pm[0x58] &= !0x08;
        self.pm[0x5a] &= !0x08;
        if self.lab_options().is_some_and(|o| o.alarm_wake) {
            self.pm[0x58] |= 0x21;
            self.pm_ram[4..8].copy_from_slice(b"RTCA");
            self.rtc = 851_428_800; // the clock as for a launch: 24 December 2026, 12:00
            self.alarm_pending = true;
        }
        if self.contents.is_some() {
            self.enable_cache_contents(); // empty after a reset: **inferred**
        }
        self.rom_exec = true;
        self.stock = Some(Box::new(Stock::default()));
        // On-chip memory above the 64 KiB the RAM launches use: the application copies a 796-byte table to
        // 0x00066400 (0x02031f28, next to its set-up of the 0xc000 block). INVENTED: plain RAM up to 0x80000; what
        // really lives there (more SRAM, or a hardware table) is unknown.
        self.extra.fill(0);
        self.r = [0; 32];
        self.pc = ROM_RESET;
        self.stop_reason = RUNNING;
    }
    /// After [`Emu::stock_reset`]: straight into the BootROM's card routine, as if the flash had been tried before. Not what the camera does with a
    /// valid flash.
    pub fn start_at_card(&mut self) {
        self.r[1] = ROM_STACK;
        self.r[9] = BOOT_FAILED;
        self.pc = ROM_SD_BOOT;
    }
    /// The BootROM's loop calls a start-up source, whose entry in its table is at `entry`.
    pub(crate) fn source_tried(&mut self, entry: u32) {
        let n = (entry.wrapping_sub(ROM_SOURCES) / 16) as usize;
        elog!(self, "BootROM: start-up source {}, {}", n + 1, SOURCES.get(n).unwrap_or(&"not in the table"));
    }

    /// The restart a program asks the watchdog for: the power-on again, through the BootROM, with what a reset is taken to leave: the RAM and
    /// the on-chip RAM, the power chip, the card. **INVENTED** that they are kept; the time goes on.
    pub fn watchdog_restart(&mut self) {
        let (sram, pm) = (self.sram.clone(), self.pm);
        self.set_cpu_hz(96_000_000);
        self.stock_reset();
        (self.sram, self.pm) = (sram, pm);
        self.pm_phase = 0;
        self.icache.drop_all();
        self.dcache.drop_all();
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
                if v & 2 != 0 && !self.dma_busy {
                    // 0xc800 bit 1 = "something new to show": the driver sets it after every change (0x0202e26c) and its
                    // tearing-effect handler starts a frame only when it is set (0x02033a60, 0x0202e290). INVENTED: starting the
                    // frame clears it, and a start while a frame is being sent does nothing. Without this each pulse restarted the
                    // frame before its end, and the frame-done callback, which moves on to the next queued picture
                    // (0x02033a20), never ran.
                    self.sprv[0xc800] &= !2;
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
                // (re/soc/sd.md: "command timeout is bit 19, physically observed"; the SDK's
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
            0x90a0 if self.lab_has_sensors() => false, // --sensors: lab.rs's two sensors take the bus
            0x90a0 => {
                self.stock_i2c_command(v);
                true
            }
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
        let (src, dst, n) = (self.sprv[b + 4], self.sprv[b + 8], self.sprv[b + 0xc].wrapping_add(1));
        if self.verbose > 0 && self.log_once(39, dst >> 12) {
            elog!(self, "DMA {:04x}: {} bytes {:08x} -> {:08x}", base, n, src, dst);
        }
        self.dma_reads("copy", src, n);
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
    /// landscape 320 x 240 NV21 picture into the portrait one the panel takes. Measured on the camera (docs/hardware/soc/copy.md): the direction, every
    /// byte, the time (1.34 ms for 320 x 240; other sizes in proportion, inferred), bit 1 of 0x898c: one plane of bytes, in 0.92 ms, where `ff` in the last
    /// place of a word becomes `fe`.
    fn rotate(&mut self) {
        let bytes_only = self.sprv[0x898c] & 2 != 0;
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
        if (sy | if bytes_only { 0 } else { suv }) & 63 != 0 || (dy | if bytes_only { 0 } else { duv }) & 31 != 0 {
            elog!(self, "rotation engine: planes at {:08x} {:08x} to {:08x} {:08x}, not multiples of 64 and 32: ignored", sy, suv, dy, duv);
            self.sprv[0x89a8] |= 1;
            return;
        }
        self.dma_reads("rotation", sy, sp * h);
        if !bytes_only {
            self.dma_reads("rotation", suv, sp * (h / 2));
        }
        let src_y = self.mem(sy, sp * h).map(|m| m.to_vec());
        let src_uv = if bytes_only { None } else { self.mem(suv, sp * (h / 2)).map(|m| m.to_vec()) };
        if let Some(src) = src_y {
            if let Some(out) = self.mem_mut(dy, dp * w) {
                for y in 0..h as usize {
                    for x in 0..w as usize {
                        // destination column = source row, destination row = w-1 - source column
                        let at = (w as usize - 1 - x) * dp as usize + y;
                        let b = src[y * sp as usize + x];
                        out[at] = if bytes_only && b == 0xff && at % 4 == 3 { 0xfe } else { b };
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
        let ticks = if bytes_only { 30 } else { 44 };
        self.rotation_done_ps = Some(self.now_ps() + ticks * crate::TICK_PS * (w * h) as u64 / (320 * 240));
    }
    /// Its registers, for every program. True when `s` is one.
    pub(crate) fn rotation_write(&mut self, s: u32, v: u32) -> bool {
        match s {
            0x898c => {
                // bit 31 starts a job (0x0202dd60) and reads as "busy" (0x0202dc0c)
                self.sprv[0x898c] = v & 0x7fff_ffff;
                if v & 0x8000_0000 != 0 {
                    self.rotate();
                }
            }
            // bit 0 = job done, cleared by writing 1 (0x0202de08)
            0x89a8 => self.sprv[0x89a8] &= !(v & 1),
            0x8990..=0x89a4 => self.sprv[s as usize] = v,
            _ => return false,
        }
        true
    }
    pub(crate) fn rotation_poll(&mut self) {
        if self.rotation_done_ps.is_some_and(|t| self.now_ps() >= t) {
            self.rotation_done_ps = None;
            self.sprv[0x89a8] |= 1;
        }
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
        let mut lines = crate::irq::ALWAYS;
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
        if self.sprv[0xc040] & 0xfff != 0 {
            lines |= 1 << 22; // JPEG decoder (handler 0x02032320)
        }
        // Capture block (0xb000..): the handler 0x0202efa8 (vector table entry 14) serves the event bits 0..9 of 0xb00c
        // (acknowledged by writing the bit back) and 0xb00c bit 15. Wired from reading the handler; only the bench's
        // capture model (--dvp) ever raises the bits: INVENTED events, see lab.rs.
        if self.lab_has_dvp() && self.sprv[0xb00c] & 0x83ff != 0 {
            lines |= 1 << 14;
        }
        self.rotation_poll();
        if self.sprv[0x89a8] & 1 != 0 {
            lines |= 1 << 23; // rotation engine done (handler 0x0202dde4)
        }
        // LCD (the handler 0x020307d8 serves 0xa804 bits 0..3 and 7; soc.rs sets bit 3 when a frame is sent).
        // Bit 4 is the panel's tearing-effect pulse, served when 0xa804 bit 20 enables it (0x020308f0); the stock
        // firmware starts each frame from it (callback 0x02033a60, set up at 0x02034d70 when the panel record at
        // flash 0x7e600 asks for TE mode). The period is the one measured on the camera (AGENTS.md: 624/32768 s).
        self.lcd_poll();
        let (now, tearing) = (self.now_ps(), self.tearing_on());
        if let Some(st) = &mut self.stock {
            if now >= st.next_te_ps {
                st.next_te_ps = now + 624 * crate::TICK_PS;
                self.lcd_flags |= if tearing { 0x10 } else { 0 };
            }
        }
        if self.lcd_flags & 0x8f != 0 || (self.lcd_flags & 0x10 != 0 && self.sprv[0xa804] & 0x10_0000 != 0) {
            lines |= 1 << 4;
        }
        lines
    }
    /// 0x480c: the lowest pending enabled line routed to vector 0x50 (0x4804 bit clear) in bits 0..4, the one routed
    /// to vector 0x80 in bits 16..20; bits 24..26 while handlers run (irq::serving); 0 when there is none. Read on the camera (irqtests, 2026-12-23): 4804 = 0 in the loader, where
    /// the USB line 15 shows in bits 0..4, and 0 with every line masked.
    fn stock_irq_number(&mut self) -> u32 {
        let pending = self.stock_irq_lines() & self.sprv[0x4800];
        let route = self.sprv[0x4804];
        let served = self.stock.as_ref().map_or(0, |st| crate::irq::serving(st.entries.iter().map(|e| e.vector)));
        crate::irq::number(pending, route) | served
    }

    /// Called after every emulated millisecond: delivers one pending interrupt if the CPU accepts it. Interrupts are
    /// thus taken only at millisecond boundaries (INVENTED granularity). SPR 0x18 bit 1 enables the lines routed to
    /// vector 0x50 and bit 2 those routed to 0x80 (the stock code sets and clears exactly these two bits around its
    /// critical sections, 0x02027a84 and 0x02027b80). As measured on the camera (irqtests, 2026-12-23): on entry SPR 0x40 = the next
    /// instruction and only the vector's own enable bit is cleared, until l.rfe; vector 0x80 goes first and interrupts a handler of
    /// 0x50, not the reverse, and neither interrupts itself. The delay of a few microseconds at most is not modelled here.
    pub(crate) fn stock_service(&mut self) {
        let Some(st) = self.stock.as_ref().filter(|_| self.stop_reason == RUNNING) else { return };
        let (inside, in_80) = (!st.entries.is_empty(), st.entries.iter().any(|e| e.vector == 0x80));
        let pending = self.stock_irq_lines() & self.sprv[0x4800];
        if pending == 0 {
            return;
        }
        let route = self.sprv[0x4804];
        let sr = self.sprv[0x18];
        let (vector, line, own) = if pending & route != 0 && sr & 4 != 0 && !in_80 {
            (0x80, (pending & route).trailing_zeros(), 4)
        } else if pending & !route != 0 && sr & 2 != 0 && !inside {
            (0x50, (pending & !route).trailing_zeros(), 2)
        } else {
            return;
        };
        let (regs, flags) = (self.r, (self.f, self.cy));
        if let Some(st) = &mut self.stock {
            st.entries.push(Entry { vector, sr18: sr, regs, flags });
            st.irq_count[line as usize] += 1;
        }
        if self.log_once(31, line) {
            elog!(self, "first interrupt on line {} (vector 0x{:02x})", line, vector);
        }
        self.sprv[0x40] = self.pc;
        self.sprv[0x18] = sr & !own;
        self.pc = if sr & 0x4000 != 0 { vector } else { crate::ROM_BASE + vector }; // as in the USB loader (re/interrupts.md)
    }
    /// l.rfe in stock mode: the end of an interrupt handler gives back SPR 0x18, the flags and the registers saved on entry.
    /// Without the flags an interrupt between a compare and its branch sent the firmware the wrong way (seen: random power-offs).
    /// Registers as measured on the camera (irqtests, 2026-12-23): after vector 0x80, whose stub (SRAM 0x2a4) saves only r9 and two SPRs, the
    /// hardware gives back r2..r13 and the odd ones from r15 on; after 0x50, whose stub saves them all, none.
    pub(crate) fn stock_rfe(&mut self, mut r: [u32; 32]) -> Option<([u32; 32], (bool, bool))> {
        let st = self.stock.as_mut()?;
        let e = st.entries.pop()?;
        self.sprv[0x18] = (self.sprv[0x18] & !6) | (e.sr18 & 6);
        if e.vector == 0x80 {
            for n in (0..32).filter(|n| crate::irq::KEPT_BY_80 >> n & 1 != 0) {
                r[n] = e.regs[n];
            }
        }
        Some((r, e.flags))
    }
}

// ---- SPI flash writes. The stock firmware programs and erases its own flash (re/stock-211646.dis: write enable sent from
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
            self.dma_reads("compositor", buf.wrapping_add((row as usize * lw) as u32), lw as u32);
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

