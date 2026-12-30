//! JT5295 peripherals, all in the SPR space (port of the retired C emulator's emu/src/soc.c). Register meanings come from the sources and notes of
//! matu6968's appotech-sdk (https://github.com/matu6968/appotech-sdk, MIT licence, ../../../rust-sdk/LICENSE-appotech-sdk)
//! and the values the first screen test (logs/lcdprobe-*.json) read from the real camera while the BootROM loader was running.
use crate::wiring::{Peripheral, FLASH_PINS, SCREEN_PINS, UART_PA7};
use crate::{elog, Emu, Host, Region, FLASH_SIZE, RUNNING, STOP_POWER_OFF, STOP_WDT_EXPIRED, STOP_WDT_RESET, TICK_PS};
use alloc::vec;

/// The flash chip's JEDEC identity as read on this project's camera. Another 211646 answers 85 60 15 (Julien Dorra's, reported in
/// github.com/juliendorra/pocket-dimensional-1000, DEVLOG.md, 2026-12-22): `Emu::flash_id` can be set to that.
pub(crate) const JEDEC: [u8; 3] = [0x5e, 0x40, 0x15];

#[inline]
pub(crate) fn clamp8(v: i32) -> u32 {
    if v < 0 {
        0
    } else if v > 255 {
        255
    } else {
        v as u32
    }
}

impl<H: Host> Emu<H> {
    /// A program in RAM and no card given (`--sd`): the slot is empty. (After a power-on stock.rs has its own empty slot.)
    fn slot_is_empty(&self) -> bool {
        self.stock.is_none() && !self.lab_has_sd()
    }
    /// The card controller with nothing in the slot, by docs/hardware/soc/sd.md, "A command": a command ends (bit 17 of 0x9880) with
    /// bit 19, no reply. That it ends at once is **invented**; no data ever comes. The other registers keep what is written.
    fn empty_slot_write(&mut self, s: u32, v: u32) {
        self.sprv[s as usize] = v;
        if s == 0x9884 {
            self.sd_empty &= !(v & (1 << 17 | 1 << 15));
            if v & 7 != 0 {
                self.sd_empty = 1 << 17 | 1 << 19;
                if self.log_once(99, 0) {
                    elog!(self, "sd: command {}: there is no card in the slot (give one with --sd FILE): no reply, bit 19 of SD_CON (9880), to this command and those after it",
                        self.sprv[0x9898] & 0x3f);
                }
            }
        }
    }
}

fn known_storage(s: u32, lab: bool) -> bool {
    (lab && crate::lab::lab_storage(s)) ||
    s == 0x11 || s == 0x18 || s == 0x20 || s == 0x30 || s == 0x40 ||       // CPU status and exception registers
        (0x1800..=0x181c).contains(&s) || (0x2000..=0x2008).contains(&s) ||  // cache control and maintenance
        (0x9940..=0x9948).contains(&s) || s == 0x8808 || s == 0x8878 ||      // the BootROM's start-up: stock.rs
        s == 0x50 || s == 0x4800 || s == 0x4804 || s == 0x4814 ||            // vector base; interrupt mask, routing, 0x4814
        (0x8000..=0x83fc).contains(&s) ||                                    // GPIO latches, direction, pulls, pin mux
        (0x8840..=0x887c).contains(&s) ||                                    // clock gates, dividers, analog control
        (0x9000..=0x900c).contains(&s) || (0x9244..=0x927c).contains(&s) ||  // SPI
        (0x9080..=0x908c).contains(&s) || (0x9100..=0x9120).contains(&s) || (0x9140..=0x9160).contains(&s) || (0x9170..=0x9178).contains(&s) ||
        (0x9800..=0x983c).contains(&s) || (0x98a8..=0x98b4).contains(&s) || (0x9840..=0x9870).contains(&s) ||  // timer; USB vendor registers
        (0xa000..=0xa0fc).contains(&s) ||                                    // USB core
        (0xa800..=0xa86c).contains(&s) || (0xc800..=0xc92c).contains(&s) || (0xd000..=0xd018).contains(&s) ||  // LCD, compositor and its run-length encoder
        (0xc000..=0xc148).contains(&s) || s == 0x8880 || s == 0xb800 ||     // JPEG (jpeg.rs)
        (0xd800..=0xd840).contains(&s) || s == 0x880c || s == 0x88e0 || s == 0x88ec || (0x9900..=0x9908).contains(&s) ||
        s == 0x88e4 || s == 0x8884 ||                                        // the PMIC bus's acknowledge (the alarm); the PSRAM controller's reset
        s == 0xf800 || s == 0xf818 || s == 0xf860 ||                         // the PSRAM's controller: start, delays looked at, ready (its timings are storage, and said to be)
        (0x8900..=0x892c).contains(&s) || (0x898c..=0x89a8).contains(&s)     // the DMA copy channels; the rotation engine (stock.rs)
}

/// The pins nothing is known to be on, on this camera (docs/hardware/camera/board.md has no line for them), by bank A to E: the emulator
/// has nothing that drives them, so as inputs they follow their pulls. PC5 to PC12 do so in panel.rs.
/// Measured on the camera for PA4 and PB3 (rust-sdk/unchecked); **inferred** for banks C and E.
const FREE_PINS: [u32; 5] = [0x0010, 0x0008, 0xe01f, 0, 0x73e1];
/// Pins that read 0 as the program's inputs whatever their pulls, as on the camera: PA13 to PA15
/// and PB7 to PB15 are not there, and
/// what holds PA5, PA12, PB2 and PB4 is not known.
const LOW_PINS: [u32; 5] = [0xf020, 0xff94, 0, 0, 0];

/// What a read of registers 0 to 3 gives (measured on the camera), before the fault that follows.
pub(crate) const NO_REGISTER: u32 = 0x6580_3200;

/// Watchdog periods in microseconds by time (bits 2:0 of SPR 0x880c), timed on the camera by timer 0
/// (rust-sdk/unchecked). 0: never timed, does not expire here.
const WDT_US: [u64; 8] = [0, 0, 0, 112_400, 449_500, 1_796_800, 7_185_200, 28_740_900];

/// One conversion, from the start to the result. Fitted to the camera's times (2026-12-25; dividers 71 and 127, which took the same): a reading by the
/// driver 25.2 us, 13.9 of them its wait before the start.
const ADC_PS: u64 = 11_500_000;
/// One started as soon as the one before has ended: 1000 in a row took 4.0 us each, the loop included.
const ADC_NEXT_PS: u64 = 3_870_000;
/// How soon that is: **invented**. Conversions 61 us apart seem to be of the long kind (the share of readings caught by a key's change).
const ADC_SOON_PS: u64 = 1_000_000;

/// The rate the UART's text is taken to be read at: that of the cameras as sold and of the BootROM.
const UART_RATE: u32 = 115_200;

/// The codec's rates by the field 7:4 of its register 0, with the CPU at 144 MHz (docs/hardware/soc/audio.md; 0: not in the table).
const CODEC_RATES: [u32; 16] = [48000, 44100, 32000, 0, 24000, 22050, 16000, 0, 12000, 11025, 8000, 0, 0, 0, 0, 0];

/// The chip's three factory words, as read on one camera from the BootROM's copies.
pub(crate) const FACTORY_WORDS: [u32; 3] = [0, 0x43, 0xce00_0000];

impl<H: Host> Emu<H> {
    /// Once a slice (1 ms): stops the emulator if the watchdog is on and was not fed for its period.
    pub(crate) fn watchdog_poll(&mut self) {
        let control = self.sprv[0x880c];
        if !self.watchdog || self.stop_reason != RUNNING || control & 0x18 != 0x18 {
            return;
        }
        let period = WDT_US[(control & 7) as usize] * 1_000_000;
        if period == 0 {
            if self.log_once(40, control) {
                elog!(self, "watchdog time {}: its period was never measured, so it does not expire here", control & 7);
            }
        } else if self.now_ps() - self.wdt_fed_ps >= period {
            elog!(self, "watchdog expired: time {} ({:.2} s), last fed at {:.4} s from pc={:08x}", control & 7,
                period as f64 / 1e12, self.wdt_fed_ps as f64 / 1e12, self.wdt_fed_pc);
            self.stop_reason = STOP_WDT_EXPIRED;
        }
    }
    pub(crate) fn set_cpu_hz(&mut self, hz: u32) {
        self.base_ps = self.now_ps();
        self.base_cycles = self.cycles;
        self.cpu_hz = hz;
        self.period_ps = (1_000_000_000_000u64 / hz as u64) as u32;
    }

    pub(crate) fn soc_init(&mut self) {
        self.sprv.fill(0);
        self.base_ps = 0;
        self.base_cycles = self.cycles;
        self.set_cpu_hz(96_000_000);
        // The state the BootROM loader hands over, read from the real camera (logs/lcdprobe-20261220-165202.json, "before").
        const SEEN: [(usize, u32); 28] = [
            (0x4800, 0x00808000), (0x8840, 0x00008000), (0x8348, 0x00000b43), (0x887c, 0x00000028), (0x886c, 0x115a3c1f),
            (0x8874, 0x00000200), (0x8388, 0x0000ffff), (0x8048, 0x0000e01f), (0x8108, 0x0000ffff), (0x8390, 0x00000fff),
            (0x8050, 0x000003e9), (0x8110, 0x000003ff), (0x8010, 0x00000016), (0x88e0, 0x00220241), (0xa800, 0x00000031),
            (0xa804, 0x00980000), (0xa808, 6), (0xa80c, 0x44), (0xa810, 0x090000ff), (0xa840, 0xf0), (0xa844, 0x140),
            (0xa848, 0xef), (0xa84c, 0x13f), (0xa854, 0x000257ff), (0xa85c, 0x82100008), (0xc800, 1), (0xc818, 0x00052081),
            (0x880c, 0x1d),
        ];
        for (s, v) in SEEN {
            self.sprv[s] = v;
        }
        // Not in that log: the colours' strength, not 0 (see stock_reset).
        self.sprv[0xc81c] = 0x707;
        // Not in that log: the sensors' supply and the printer's pins, as the stock boot leaves them (traced in this emulator, re/cold-start.md).
        self.sprv[0x8868] = 0x0440da2e;
        self.sprv[0x8380] = 0x288;
        // Nor these, which say where the flash, the card and the UART are and that they are on: as the stock boot leaves them (traced in this
        // emulator). PA7 is no longer the UART's then (0x8100 bit 7): the stock firmware takes it for its light.
        for (s, v) in [(0x8344, 0x0011_0000), (0x8340, 0xc0), (0x8100, 0xd07), (0x9080, 0x10), (0x9280, 0x1000), (0x9000, 0x0111_5005), (0x8880, 4), (0x8884, 1)] {
            self.sprv[s] = v;
        }
        // The UART's divider is the stock firmware's, written for 144 MHz (1249), while the loader runs the CPU at 96 MHz: 76800 baud until the
        // program writes its own (docs/hardware/soc/uart.md).
        self.sprv[0x9084] = 1249;
        self.uart_rate = 0;
        // The sound's filter, which the stock firmware sets before its first sound (its table at 0x0206a32c).
        self.filter = crate::STOCK_FILTER.map(|c| c as u32);
        self.psram_started = true;
        // What sdk/src/clock.c requires of a USB launch ("loader-96"): the 96 MHz PLL pair and the timer set-up.
        self.sprv[0x8858] = 0x1623;
        self.sprv[0x885c] = 0x0b71b000;
        self.sprv[0x9800] = 0x721;
        self.sprv[0x9808] = 0x3fff;
        self.pmic = [0; 256];
        self.pmic[0x40] = 0x16;
        self.pmic[0x42] = 0x50;
        self.pmic[0x44] = 0x00;
        self.pmic[0x54] = 0x21;
        self.pmic[0x58] = 0x0c;
        self.pmic[0x5a] = 0x08; // same log
        self.timers = Default::default();
        self.pmic_phase = 0;
        self.key_wave.clear();
        self.adc_running = false;
        self.adc_end_ps = 0;
        self.lcd_flags = 0x10;
        self.dma_busy = false;
        self.aq_count = 0;
        self.a_playing = false;
        self.a_remaining = 0;
        self.a_status = 0;
        self.a_time_ps = 0;
    }

    // ---- the PMIC (power-management chip) behind 0x88e0/0x88ec (sdk/src/power.c): address byte, then value byte; odd address = write to address-1
    pub fn backlight(&self) -> bool {
        self.pmic[0x54] & 0x40 != 0
    }
    fn pmic_byte(&mut self, value: u32) {
        if !self.clocked(Peripheral::PmicBus) {
            return;
        }
        if self.sprv[0x88e0] & 0x100 == 0 {
            if self.log_once(10, self.pc) {
                elog!(self, "PMIC data byte written outside a transaction: ignored");
            }
            return;
        }
        if self.pmic_phase == 0 {
            self.pmic_address = value as u8;
            self.pmic_out = 0;
        } else if matches!(self.pmic_address, 0xe0 | 0xf0 | 0x50 | 0x51 | 0x52 | 0x53) {
            self.pmic_clock(value as u8);
        } else if self.pmic_phase == 1 {
            if self.pmic_address & 1 != 0 {
                let reg = (self.pmic_address & 0xfe) as usize;
                let old = self.pmic[reg] as u32;
                self.pmic[reg] = value as u8;
                self.pmic_out = 0;
                if reg == 0x54 && ((old ^ value) & 0x40) != 0 {
                    elog!(self, "backlight {} (PMIC 0x54 = {:02x})", if value & 0x40 != 0 { "ON" } else { "off" }, value & 255);
                    self.panel_light();
                } else if self.verbose != 0 {
                    elog!(self, "PMIC write {:02x} = {:02x}", reg, value & 255);
                }
                if reg == 0x40 && value == 0x02 {
                    elog!(self, "PMIC 0x40 = 02: main power domain released");
                    self.stop_reason = STOP_POWER_OFF;
                }
            } else {
                // 0x42 read 0x50 on the camera whatever was written to it
                self.pmic_out = match self.pmic_address {
                    0x42 => 0x50,
                    n => self.pmic[n as usize],
                };
            }
        } else if self.log_once(93, 0) {
            // What the camera's chip does with them is not known: only one command to a selection was ever sent there.
            elog!(self, "PMIC: bytes after a finished command in one selection are ignored: deselect between commands (byte {:02x} after command {:02x}; clear bit 8 of PMIC_CON (88e0), then set it again)", value, self.pmic_address);
        }
        self.pmic_phase = self.pmic_phase.wrapping_add(1);
    }

    // The chip's clock and its few bytes of memory, as the stock firmware uses them (0x0202a854, 0x0202a8dc, 0x0202a71c, 0x0202a7b8):
    // e0 reads a count of seconds (4 bytes, high first), f0 sets it; 51 sets the alarm, a count too; 52 and 53 read and write the memory, an address first.
    // That the count goes on by itself at one a second is **invented** from how the firmware uses it.
    fn pmic_clock(&mut self, value: u8) {
        let n = self.pmic_phase - 1;
        let seconds = (self.now_ps() / 1_000_000_000_000) as u32;
        match self.pmic_address {
            0xe0 => self.pmic_out = self.rtc.wrapping_add(seconds).to_be_bytes()[n as usize & 3],
            0xf0 => {
                let mut b = self.rtc.wrapping_add(seconds).to_be_bytes();
                b[n as usize & 3] = value;
                self.rtc = u32::from_be_bytes(b).wrapping_sub(seconds);
            }
            // the stock firmware never reads the alarm: that command 50 gives back what 51 wrote, as a register's even number does, is INFERRED
            0x50 => self.pmic_out = self.alarm_at.to_be_bytes()[n as usize & 3],
            0x51 => {
                let mut b = self.alarm_at.to_be_bytes();
                b[n as usize & 3] = value;
                self.alarm_at = u32::from_be_bytes(b);
                self.alarm_set = n == 3;
            }
            _ if n == 0 => self.pmic_ram_at = value,
            command => {
                let at = (self.pmic_ram_at as u32 + n - 1) as usize % self.pmic_ram.len();
                if command == 0x52 {
                    self.pmic_out = self.pmic_ram[at];
                } else {
                    self.pmic_ram[at] = value;
                }
            }
        }
    }

    // Bit 1 of 0x88e0 once the count has reached the alarm, while bits 0x21 of register 0x58 are set; a 1 written to bit 1 of
    // 0x88e4 clears it. The camera's waking was seen; that the bit comes of those two register bits is **invented**.
    fn alarm_poll(&mut self) -> u32 {
        let now = self.rtc.wrapping_add((self.now_ps() / 1_000_000_000_000) as u32);
        if self.alarm_set && self.pmic[0x58] & 0x21 == 0x21 && now >= self.alarm_at {
            (self.alarm_set, self.alarm_pending) = (false, true);
        }
        (self.alarm_pending as u32) << 1
    }

    /// The chip as a stock firmware that has run leaves it, its clock at `seconds` since 2000: for a program launched into RAM.
    pub fn set_clock(&mut self, seconds: u32) {
        self.rtc = seconds;
        self.pmic_ram[4..8].copy_from_slice(b"RTC\0");
    }

    // ---- key ladder and the other ADC channels (sdk/src/adc.c)
    /// What ADC channel 3 reads from now on.
    pub fn set_key_adc(&mut self, value: u32) {
        self.set_key_wave(&[(self.now_ps(), value)]);
    }
    /// What ADC channel 3 reads from each of these times on (ps, in order), in place of what was set for those times before.
    pub fn set_key_wave(&mut self, wave: &[(u64, u32)]) {
        self.adc_run();
        let Some(&(from, _)) = wave.first() else { return };
        self.key_wave.retain(|e| e.0 < from);
        // a conversion under way may still ask for what was there when it began
        let begun = if self.adc_running { self.adc_start_ps } else { from };
        let old = self.key_wave.iter().rposition(|e| e.0 <= begun).unwrap_or(0);
        self.key_wave.drain(..old);
        self.key_wave.extend_from_slice(wave);
    }
    fn key_at(&self, ps: u64) -> u32 {
        self.key_wave.iter().rev().find(|e| e.0 <= ps).or(self.key_wave.first()).map_or(crate::ADC_IDLE, |e| e.1)
    }
    /// Ends the conversion under way once its time has come.
    fn adc_run(&mut self) {
        if !self.adc_running || self.now_ps() < self.adc_end_ps {
            return;
        }
        self.adc_running = false;
        let bit = (self.adc_end_ps - self.adc_start_ps) * 2 / 23; // 1 us of the 11.5
        let control = self.sprv[0x9170];
        self.sprv[0x9178] = match control & 15 {
            // One bit after the other from the highest down, each against the input of its moment: a key pressed or let go meanwhile gives
            // 896, 960, 511, 767 and so on, as 13 of the 108 changes recorded on the camera did (re/keys/settling.csv). Inferred from those.
            3 => (0..10).fold(0, |found, n| {
                let tried = found | 0x200 >> n;
                if self.key_at(self.adc_end_ps - (9 - n) * bit) >= tried { tried } else { found }
            }),
            channel => self.adc_convert(channel),
        };
        let next = if control & 0x1000 != 0 { control >> 8 & 15 } else { control & 15 };
        self.sprv[0x9170] = control & !0x8f | next;
    }
    /// 0x9170: bits 13 to 31 read 0, and bit 7 too (seen after a conversion).
    fn adc_control(&mut self) -> u32 {
        self.adc_run();
        self.sprv[0x9170] & 0x1f3f | (self.adc_running as u32) << 6
    }
    fn adc_write_control(&mut self, v: u32) {
        self.adc_run();
        let rises = v & !self.sprv[0x9170] & 0x80 != 0;
        self.sprv[0x9170] = v & 0x1fbf;
        if rises && !self.adc_running && self.clocked(Peripheral::Adc) {
            let now = self.now_ps();
            let soon = self.adc_end_ps != 0 && now < self.adc_end_ps + ADC_SOON_PS;
            (self.adc_running, self.adc_start_ps) = (true, now);
            self.adc_end_ps = now + if soon { ADC_NEXT_PS } else { ADC_PS };
        }
    }
    fn adc_convert(&mut self, channel: u32) -> u32 {
        match channel {
            1 if self.lab_adc1().is_some() => self.lab_adc1().unwrap_or(0), // bench model: the head thermistor
            // battery divider: invented value, 600, which the stock battery driver (0x02002a78, which
            // refuses to start below 3.25 V) and the SDK's formula with calibration 800 both read as about 3.9 V
            9 => 600,
            11 => 246, // internal reference: the value research/battery-spi.md quotes
            _ => {
                if self.log_once(11, channel) {
                    elog!(self, "ADC channel {} is not modelled: reads 0", channel);
                }
                0
            }
        }
    }

    // ---- screen: PIO bytes through 0xa858, frames through the compositor (sdk/src/display_st7789.c)
    #[inline]
    pub(crate) fn rs_is_data(&self) -> bool {
        (self.sprv[0x8010] >> 2) & 1 != 0 // PE2
    }
    pub(crate) fn lcd_poll(&mut self) {
        if self.dma_busy && self.now_ps() >= self.dma_done_ps {
            self.dma_busy = false;
            self.lcd_flags |= 8;
            self.sprv[0xc80c] |= 1;
        }
        if self.lab_options().is_some_and(|o| o.te_ms > 0.0) {
            self.lab_lcd_poll();
        } else if self.stock.is_none() && self.te_on() && self.sprv[0xa800] & 0x20 != 0 {
            // The panel's own period, measured on the camera; `--te-ms` gives another. (In stock mode: stock.rs.)
            let epoch = self.now_ps() / crate::panel::REFRESH_PS;
            if epoch != self.te_epoch {
                self.te_epoch = epoch;
                self.lcd_flags |= 0x10;
            }
        }
    }
    /// The free-running counter's count: 32 bits at the CPU's clock (**inferred** from the 5 s limit the stock firmware waits for, 0x0202939c), up
    /// to the limit in 0x9904 and round again.
    fn counter_now(&self) -> u32 {
        let (count, since) = self.counter;
        let Some(since) = since else { return count };
        let now = count as u64 + (self.cycles - since);
        match self.sprv[0x9904] {
            u32::MAX | 0 => now as u32,
            limit => (now % (limit as u64 + 1)) as u32,
        }
    }
    pub(crate) fn region(&self, region: &Region) -> &[u8] {
        match region {
            Region::Ddr => &self.ddr[..],
            Region::Sram => &self.sram[..],
            Region::Rom => &self.rom[..],
            Region::Extra => &self.extra[..],
        }
    }

    // ---- SPI NOR flash on 0x9000/0x9244.. (sdk/src/spi.c). Writes change the in-memory copy only.
    fn flash_mut(&mut self) -> &mut [u8] {
        self.flash_written = true;
        self.flash.get_or_insert_with(|| vec![0xffu8; FLASH_SIZE as usize])
    }
    pub(crate) fn flash_byte(&mut self, out: u32) -> u32 {
        let mut input = 0xff;
        let n = self.flash_count;
        self.flash_count = self.flash_count.wrapping_add(1);
        self.flash_bytes += 1;
        if n == 0 {
            self.flash_command = out;
            self.flash_address = 0;
            // The BootROM sends three commands of a NAND flash to whatever chip is there before it reads the header: ff (reset), 0f with c0 (its
            // status) and, if that says busy, 13 (docs/hardware/soc/boot.md, bootrom.md `flash_start`). A NOR chip knows none of them, and what it
            // answers does not matter to the ROM: nothing is said of them when the ROM sends them.
            let roms = matches!(out, 0xff | 0x0f | 0x13) && (crate::ROM_BASE..crate::ROM_BASE + crate::ROM_SIZE).contains(&self.pc);
            if !matches!(out, 0x9f | 0x05 | 0x35 | 0x06 | 0x03 | 0x02 | 0x20) && !roms && !(self.stock.is_some() && matches!(out, 0xd8 | 0xc7 | 0x60)) && self.log_once(16, out) {
                elog!(self, "SPI flash command {:02x} is not modelled: the chip does nothing and answers ff", out);
            }
            // a busy chip takes nothing but the reading of its status
            if self.now_ps() < self.flash_busy_until && !matches!(out, 0x05 | 0x35) {
                self.flash_command = 0;
            } else if out == 0x06 {
                self.flash_wel = true;
            }
            return input;
        }
        match self.flash_command {
            0x9f => input = self.flash_id[((n - 1) % 3) as usize] as u32,
            0x05 => {
                input = self.flash_status[0] as u32 | if self.flash_wel { 2 } else { 0 } | (self.now_ps() < self.flash_busy_until) as u32;
                if self.flash_skip {
                    self.pass(self.flash_busy_until.saturating_sub(self.now_ps()));
                }
            }
            0x35 => input = self.flash_status[1] as u32,
            0x03 => {
                if n <= 3 {
                    self.flash_address = self.flash_address << 8 | out;
                } else {
                    let a = (self.flash_address % FLASH_SIZE) as usize;
                    self.flash_address = self.flash_address.wrapping_add(1);
                    input = match &self.flash {
                        Some(flash) => flash[a] as u32,
                        None => 0xff,
                    };
                    if let Some((at, bit, crate::FlashFault::Weak)) = self.flash_fault {
                        if a == at as usize && input & 1 << bit == 0 {
                            self.flash_fault_reads += 1;
                            input |= (self.flash_fault_reads & 1) << bit;
                        }
                    }
                }
            }
            0x02 => {
                if n <= 3 {
                    self.flash_address = self.flash_address << 8 | out;
                } else if self.flash_wel && !self.guard_flash() && !self.flash_locked && self.flash_status[0] & 0x1c == 0 {
                    let a = (self.flash_address % FLASH_SIZE) as usize;
                    self.flash_address = self.flash_address.wrapping_add(1);
                    let mut value = out as u8;
                    if let Some((at, bit, crate::FlashFault::WontClear)) = self.flash_fault {
                        value |= ((a == at as usize) as u8) << bit;
                    }
                    self.flash_mut()[a] &= value;
                    self.flash_busy_until = self.now_ps() + self.flash_times.1;
                }
            }
            0x20 => {
                if n <= 3 {
                    self.flash_address = self.flash_address << 8 | out;
                }
                if n == 3 && self.flash_wel && !self.guard_flash() && !self.flash_locked && self.flash_status[0] & 0x1c == 0 {
                    let start = (self.flash_address % FLASH_SIZE & !0xfff) as usize;
                    let kept = match self.flash_fault {
                        Some((at, bit, crate::FlashFault::WontSet)) if at as usize & !0xfff == start => {
                            Some((at as usize, self.flash_mut()[at as usize] | !(1 << bit)))
                        }
                        _ => None,
                    };
                    self.flash_mut()[start..start + 0x1000].fill(0xff);
                    if let Some((at, value)) = kept {
                        self.flash_mut()[at] &= value;
                    }
                    self.flash_busy_until = self.now_ps() + self.flash_times.0;
                    elog!(self, "SPI flash sector {:06x} erased (in the emulator's memory copy only)", self.flash_address & !0xfff);
                }
            }
            0xd8 | 0xc7 | 0x60 if self.stock.is_some() => self.stock_flash_erase(n, out),
            _ => {}
        }
        if self.flash_command == 0x02 && n == 4 && self.stock.is_some() {
            self.stock_flash_program_start();
        }
        input
    }
    /// One step of the flash key's shift register: 0x9268 is its state, 0x9264 its feedback.
    fn flash_key_step(&mut self) {
        let k = self.sprv[0x9268];
        self.sprv[0x9268] = if k & 1 != 0 { (k ^ self.sprv[0x9264]) >> 1 | 0x8000_0000 } else { k >> 1 };
    }
    /// A block's bytes are in memory, and its flag up, once they have come over the wire.
    pub(crate) fn spi_arrive(&mut self, now: bool) {
        let at = self.now_ps();
        if let Some((_, address, bytes)) = self.spi_block.take_if(|b| now || b.0 <= at) {
            for (i, byte) in (0..).zip(bytes) {
                if let Some(p) = self.mem_mut(address.wrapping_add(i), 1) {
                    p[0] = byte;
                }
            }
            self.spi_flags |= 2;
        }
    }
    fn spi_start(&mut self, value: u32) {
        self.spi_arrive(true);
        self.spi_flags &= !((value >> 16) & 0x3ff);
        if value & 3 != 0 && !self.clocked(Peripheral::Flash) {
            return; // nothing is sent, and no transfer ends
        }
        // 0x8344 bits 20 and 21 put the port on this camera's flash pins (1) or on others (2; BootROM tables 0x10663c and 0x1065dc), where
        // nothing is. With the pins not routed, or not the peripheral's, the transfer takes place and reads ff.
        let wired = self.sprv[0x8344] >> 20 & 3 == 2 || value & 3 == 0 || self.routed_or_said(&FLASH_PINS);
        let selected = self.sprv[0x9000] & 0x4000 == 0 && self.sprv[0x8344] >> 20 & 3 != 2 && wired;
        // The flash key, as measured on the camera (re/bootrom-hidden.md, "What the flash key does"): what comes in is XORed with the shift
        // register, bytes after a step, DMA words before it. Whether what is sent changes was not tried: here it does not, and makes no step.
        // Only here: the BootROM sets the key around its reads of the card too (0x1019f0), whose data comes in by another controller (lab.rs).
        // That data is not changed: measured on the camera (re/bootrom-hidden/cardkey.py).
        let key = self.sprv[0x9000] & 0x20 != 0;
        if value & 1 != 0 {
            let mut input = if selected { self.flash_byte(self.sprv[0x9250] & 255) } else { 0xff };
            if self.sprv[0x9000] & 0x80 != 0 {
                if key {
                    self.flash_key_step();
                    input ^= self.sprv[0x9268] & 0xff;
                }
                self.sprv[0x9250] = input;
            }
            self.spi_flags |= 1;
        }
        if value & 2 != 0 {
            let length = self.sprv[0x9254].wrapping_add(1).wrapping_mul(4);
            let address = self.sprv[0x9258];
            if self.locate(address, length, true).is_none() {
                if self.log_once(17, self.pc) {
                    elog!(self, "SPI DMA to {:08x} + {} outside memory: ignored", address, length);
                }
            } else if self.sprv[0x900c] & 0x80 != 0 {
                // One line, a bit a clock. At 144 MHz the flash read right with a divider of 1 (18 MHz) and wrong with 0, 36 MHz (camera).
                let clocks = 4 * (self.sprv[0x924c] as u64 + 1);
                let wrong = self.cpu_hz as u64 / clocks >= 36_000_000;
                if wrong && self.log_once(17, 0x924c) {
                    elog!(self, "the flash is read at {} MHz: too fast, the bytes are wrong", self.cpu_hz as u64 / clocks / 1_000_000);
                }
                let mut bytes = alloc::vec::Vec::with_capacity(length as usize);
                for i in 0..length {
                    let mut byte = if selected { self.flash_byte(0xff) as u8 } else { 0xff };
                    if wrong {
                        byte = byte.rotate_right(1);
                    }
                    if key {
                        byte ^= self.sprv[0x9268].to_le_bytes()[i as usize & 3];
                        if i & 3 == 3 {
                            self.flash_key_step();
                        }
                    }
                    bytes.push(byte);
                }
                self.spi_block = Some((self.now_ps() + 8 * length as u64 * clocks * self.period_ps as u64, address, bytes));
                return;
            } else {
                for i in 0..length {
                    if selected {
                        let byte = self.mem(address.wrapping_add(i), 1).map_or(0, |p| p[0]);
                        self.flash_byte(byte as u32);
                    }
                }
            }
            self.spi_flags |= 2;
        }
    }

    // ---- audio DAC 0x9140.. (sdk/src/audio.c): 16-bit mono blocks by DMA, with a one-deep queue; codec registers through 0x915c/0x9160
    fn audio_stop_playing(&mut self) {
        self.a_playing = false;
        self.a_status |= 4;
        self.a_remaining = 0;
    }
    fn audio_run(&mut self) {
        let now = self.now_ps();
        let step = 1_000_000_000_000u64 / self.a_rate as u64;
        let mut buffer = [0i16; 256];
        let mut n = 0;
        while now - self.a_time_ps >= step {
            self.a_time_ps += step;
            let mut sample = 0i16;
            if self.a_playing {
                if self.aq_count == 0 {
                    self.audio_stop_playing();
                } else {
                    let address = self.aq[0].0.wrapping_add(self.a_position.wrapping_mul(2));
                    self.dma_reads("sound", address, 2);
                    if let Some(p) = self.mem(address, 2) {
                        sample = i16::from_le_bytes([p[0], p[1]]);
                    }
                    if !self.sound_heard() {
                        sample = 0;
                    }
                    if self.a_remaining != 0 {
                        self.a_remaining -= 1;
                    }
                    self.a_position = self.a_position.wrapping_add(1);
                    if self.a_position >= self.aq[0].1 {
                        self.a_position = 0;
                        self.aq_count -= 1;
                        self.aq.copy_within(1..1 + self.aq_count, 0);
                        if self.aq_count == 0 {
                            self.audio_stop_playing();
                        } else if self.stock.is_some() {
                            self.a_status |= 2; // stock mode: "queue slot free" event (stock.rs)
                        }
                    }
                }
            }
            buffer[n] = sample;
            n += 1;
            if n == 256 {
                self.host.audio(&buffer, self.a_rate);
                n = 0;
            }
        }
        if n != 0 {
            self.host.audio(&buffer[..n], self.a_rate);
        }
    }
    /// Call regularly (every emulated millisecond): audio.
    pub fn service(&mut self) {
        self.supplies_watched();
        self.unseen_said();
        self.audio_run();
        self.mic_run();
        if self.lab.is_some() {
            self.lab_service();
        }
    }
    /// After a power-on only the finger on POWER keeps the camera on until the program has written 06 to register 40 of the PMIC
    /// (docs/hardware/camera/power.md). How long a finger stays is nobody's to say, so the camera stays on here; the log says once that a
    /// program of the flash or the card is still without that write one second after the power-on. The BootROM's loader is not a program.
    fn supplies_watched(&mut self) {
        let (now, pc) = (self.now(), self.pc);
        let Some(stock) = self.stock.as_mut() else { return };
        if stock.supplies_said || now - stock.on_since < 1.0 || self.pmic[0x40] & 6 == 6 || (0x10_0000..0x10_7000).contains(&pc) {
            return;
        }
        stock.supplies_said = true;
        elog!(self, "one second after power-on the PMIC was not told to keep the camera on (register 40 = {:02x}, without 06): the camera would turn off when POWER is let go; it stays on here", self.pmic[0x40]);
    }
    /// The rate played: the table's for the code in the codec's register 0, times the CPU's clock / 144 MHz (docs/hardware/soc/audio.md: codes 2, 6
    /// and 10 measured at 144 MHz and 0, 4, 6 and 8 at 96 MHz, on other cameras; the rule for other clocks and codes is **inferred**),
    /// and through the divider of CLK_CON1 27:24, 12 as every program known sets it at 144 MHz (at 192 MHz with 16: 16000 a second again, camera).
    fn codec_rate(&mut self) -> u32 {
        let code = (self.codec[0] >> 4) & 15;
        let mut at_144 = CODEC_RATES[code as usize];
        if at_144 == 0 {
            if self.log_once(18, code) {
                elog!(self, "audio rate code {} is not one of the known ones (0, 1, 2, 4, 5, 6, 8, 9, 10): taken as code 6, 16000 Hz at 144 MHz", code);
            }
            at_144 = 16000;
        }
        let divider = match self.sprv[0x884c] >> 24 & 15 {
            0 => 12, // not set
            n => n as u64 + 1,
        };
        ((at_144 as u64 * self.cpu_hz as u64 * 12 + 72_000_000 * divider) / (144_000_000 * divider)).max(1) as u32
    }
    /// After a change of the code or of the CPU's clock: what was due at the old rate goes out first, then the rate follows.
    pub(crate) fn audio_rate_changed(&mut self) {
        if self.cpu_hz == 0 || self.a_rate == 0 {
            return;
        }
        self.audio_run();
        let rate = self.codec_rate();
        if rate != self.a_rate {
            if self.a_playing {
                elog!(self, "sound: the rate changes while a block plays, {} to {} samples a second (code {}, CPU clock {} Hz)", self.a_rate, rate, self.codec[0] >> 4 & 15, self.cpu_hz);
            }
            self.a_rate = rate;
        }
    }

    /// Does what is played reach the loudspeaker? Not with the filter's coefficients all 0 (**inferred**: a filter of zeros gives zeros),
    /// nor with the amplifier off (0x8874 low byte, `bb` in the stock firmware while it plays; that 0 is silent is **inferred**).
    fn sound_heard(&mut self) -> bool {
        if self.filter == [0; 27] {
            if self.log_once(66, 0) {
                elog!(self, "sound is played with the filter's coefficients all 0 (codec register 15): silence");
            }
            return false;
        }
        if self.sprv[0x8874] & 0xff == 0 {
            if self.log_once(66, 1) {
                elog!(self, "sound is played with the amplifier off (PWR_CON3 (8874) low byte 0): silence");
            }
            return false;
        }
        true
    }
    /// The UART's text is shown line by line: this shows what was sent since the last end of line, for the end of a run.
    pub fn uart_flush(&mut self) {
        if self.uart_n != 0 {
            let now = self.now_ps();
            self.host.uart_line(now, &self.uart_line[..self.uart_n]);
            self.uart_n = 0;
        }
    }
    /// The UART's rate: the CPU's clock / (divider + 1) (docs/hardware/soc/uart.md; the divider is read from the stock firmware, 1249 at 144 MHz, and
    /// that it counts the CPU's clock at other frequencies is **inferred**). The text is shown whatever the rate; the log gives the rate at the first
    /// byte and after each change, and says when a receiver at 115200 would not have understood it.
    fn uart_rate_said(&mut self) {
        let (hz, divider) = (self.cpu_hz as u64, self.sprv[0x9084] as u64);
        let rate = (hz / (divider + 1)) as u32;
        if rate == self.uart_rate {
            return;
        }
        self.uart_rate = rate;
        if rate.abs_diff(UART_RATE) * 100 <= UART_RATE * 3 {
            elog!(self, "UART: {} baud (CPU clock {} Hz, divider {})", rate, hz, divider);
        } else {
            elog!(self, "UART: {} baud (CPU clock {} Hz, divider {}), not {}: a receiver at {} would not read this text on the camera; shown here all the same. The divider for {} at this clock is {}",
                rate, hz, divider, UART_RATE, UART_RATE, UART_RATE, (hz + UART_RATE as u64 / 2) / UART_RATE as u64 - 1);
        }
    }
    /// A byte written to the UART's data register. It is sent if the UART is on (0x9080 bit 4), and leaves the chip if its output has a
    /// pin: PA7 on this camera. Text that has no pin is shown all the same, since our programs send theirs that way for the emulator, unless
    /// `uart_pin_only`.
    fn uart_put(&mut self, c: u32) {
        if !self.clocked(Peripheral::Uart) {
            return;
        }
        if self.sprv[0x9080] & 0x10 == 0 {
            if self.log_once(67, 0) {
                elog!(self, "a byte is written to the UART while it is off (UART0_CON (9080) bit 4 clear), at pc={:08x}: not sent", self.pc);
            }
            return;
        }
        self.uart_rate_said();
        if !self.routed(&UART_PA7) {
            if self.log_once(67, 1) {
                elog!(self, "the UART sends with its output on no pin (PMUX_CON0 (8340) bits 9:5 = {}, GPIOA_FEN (8100) bit 7 = {}; PA7 wants 6 and 1): on the camera nothing would be seen{}",
                    self.sprv[0x8340] >> 5 & 31, self.sprv[0x8100] >> 7 & 1, if self.uart_pin_only { "; not shown" } else { "; shown here all the same" });
            }
            if self.uart_pin_only {
                return;
            }
        }
        let c = c as u8;
        if c == b'\r' {
            return;
        }
        if c == b'\n' || self.uart_n == self.uart_line.len() - 1 {
            let now = self.now_ps();
            self.host.uart_line(now, &self.uart_line[..self.uart_n]);
            self.uart_n = 0;
            if c == b'\n' {
                return;
            }
        }
        self.uart_line[self.uart_n] = c;
        self.uart_n += 1;
    }

    /// The JPEG peripheral's clock (clock gate 31). Its 40 filter words (eight from 0xc084, 32 from 0xc0c4) are not judged: what the peripheral does without
    /// them is not known, the log only says so.
    fn jpeg_ready(&mut self) -> bool {
        if !self.clocked(Peripheral::Jpeg) {
            return false;
        }
        self.jpeg_reset_said();
        if (0xc084..=0xc0a0).chain(0xc0c4..=0xc140).step_by(4).all(|s| self.sprv[s] == 0) && self.log_once(76, 0) {
            elog!(self, "JPEG: the 40 filter words (JPEG0_COEF0 (c084).., JPEG0_COEF8 (c0c4)..) are all 0: what the camera gives then is not known; the job is done all the same");
        }
        true
    }
    /// The JPEG peripheral's reset (0x8880 bit 2): the stock firmware clears and sets it before each use. What the register holds after a reset
    /// of the chip is not known, so a peripheral never let go is not refused: the log says so.
    fn jpeg_reset_said(&mut self) {
        if self.sprv[0x8880] & 4 == 0 && self.log_once(81, 0) {
            elog!(self, "the JPEG peripheral is used with its reset bit clear (RST_CON0 (8880) bit 2): whether it works so on the camera is not known; it does here");
        }
    }
    /// The PSRAM's controller, 0xf800..: the stock bootstrap lets its reset go (0x8884 bit 0), writes the timings, then 1 here, and waits for
    /// 0xf860 to read 3 (on-chip 0x15f4..0x1884). Here that write starts the chip; the timings are not judged, the chip's answers are **invented**.
    fn psram_control(&mut self, v: u32) {
        if v & 1 != 0 && !self.psram_started {
            if self.sprv[0x8884] & 1 == 0 {
                if self.log_once(68, 0) {
                    elog!(self, "the PSRAM's controller is started (PSRAM_START (f800)) while held in reset (RST_CON1 (8884) bit 0 clear): it does not start");
                }
                return;
            }
            if !self.psram_delays_read {
                elog!(self, "the PSRAM is started without its delays having been looked at (PSRAM_CAL (f818) was never read): what the camera's chip does then is not known; it starts here");
            }
            self.psram_started = true;
            elog!(self, "the PSRAM is started (PSRAM_START (f800) = {:x}, pc={:08x})", v, self.pc);
        }
    }

    /// The three DMA copy channels at 0x8900, 0x8910, 0x8920, as the stock routines use them (0x02027834, 0x02027954, 0x020278f4,
    /// 0x020279f8): control = 8 acknowledges, 1 switches on; source at +4, destination at +8; writing the length less one at +c starts; then
    /// they wait for bit 1 of the control. Measured on the camera (re/cpu.md): they do not read the BootROM, such a copy never ends and
    /// writes nothing. **Invented**: the copy is done at once. That a channel which is off does nothing is **inferred**.
    fn dma_copy_write(&mut self, s: u32, v: u32) -> bool {
        if !(0x8900..=0x892c).contains(&s) {
            return false;
        }
        let i = s as usize;
        match s & 0xf {
            0 => self.sprv[i] = v & !0xa | if v & 8 == 0 { self.sprv[i] & 2 } else { 0 },
            0xc => {
                self.sprv[i] = v;
                self.dma_copy_start(s - 0xc);
            }
            _ => self.sprv[i] = v,
        }
        true
    }
    fn dma_copy_start(&mut self, base: u32) {
        let b = base as usize;
        let (from, to, n) = (self.sprv[b + 4], self.sprv[b + 8], self.sprv[b + 0xc].wrapping_add(1));
        if self.sprv[b] & 1 == 0 {
            if self.log_once(69, base) {
                elog!(self, "DMA copy channel {}: a length is written while the channel is off (bit 0 of its control): nothing is copied", crate::regnames::Label(base));
            }
            return;
        }
        if !self.clocked(Peripheral::Copy) {
            return;
        }
        if self.verbose > 0 && self.log_once(39, to >> 12) {
            elog!(self, "DMA copy channel {}: {} bytes {:08x} -> {:08x}", crate::regnames::Label(base), n, from, to);
        }
        let in_ram = |a: u32| a.wrapping_sub(crate::DDR_BASE) < crate::DDR_SIZE || a < crate::SRAM_SIZE;
        if !in_ram(from) || self.locate(from, n, false).is_none() || self.locate(to, n, true).is_none() {
            if self.log_once(36, base) {
                elog!(self, "DMA copy channel {}: {} bytes from {:08x} to {:08x}, not all in RAM: it never ends, as on the camera with the BootROM as the source", crate::regnames::Label(base), n, from, to);
            }
            return;
        }
        self.dma_reads("copy", from, n);
        let data = self.mem(from, n).map(|m| m.to_vec()).unwrap_or_default();
        if let Some(out) = self.mem_mut(to, n) {
            out.copy_from_slice(&data);
        }
        self.sprv[b] |= 2;
    }

    /// The levels of a bank as read, `level` being what the models give: a pin with nothing on it (FREE_PINS) that is the program's own
    /// (0x8100 clear) and an input reads 1 with its pull-up on and 0 with its pull-down on.
    /// Measured on
    /// the camera, as is that some read 0 all the same (LOW_PINS) and that the forces (0x81c0,
    /// 0x8200) change nothing. With neither, or both, it reads what was last
    /// written to its level, as before (**invented**: a floating pin reads anything).
    pub(crate) fn pulled(&self, s: u32, level: u32) -> u32 {
        let i = s as usize;
        let bank = (i - 0x8000) / 4;
        let inputs = self.sprv[i + 0x40] & !self.sprv[i + 0x100];
        let (floating, level) = (FREE_PINS[bank] & inputs, level & !(LOW_PINS[bank] & inputs));
        let (up, down) = (self.sprv[i + 0x80] & floating, self.sprv[i + 0xc0] & floating);
        level & !(down & !up) | (up & !down)
    }

    /// Where an interrupt or an exception goes with bit 14 of SPR 0x18 set: the base in SPR 0x50 plus the vector's number, and whether its
    /// 16-byte slot holds no code (four zero words in the RAM, or no memory there), which the log says once. Only base 0 was ever seen on the
    /// camera (the stock bootstrap and our programs write 0): another base is **inferred** from the OpenRISC manual's register of that number.
    pub(crate) fn vector_slot(&mut self, vector: u32, what: &str) -> (u32, bool) {
        let base = self.sprv[0x50];
        let at = base.wrapping_add(vector);
        let empty = self.mem(at, 16).is_none_or(|slot| slot.iter().all(|&b| b == 0));
        if empty && self.log_once(97, at) {
            elog!(self, "{} for vector {:02x}, base {:08x} (SPR CPU_VBASE (0050)): the slot at {:08x} holds no code (16 zero bytes, or no memory)", what, vector, base, at);
        }
        (at, empty)
    }

    // ---- register table
    pub(crate) fn spr_read(&mut self, s: u32) -> u32 {
        self.spr_reads += 1;
        let s = s & 0xffff;
        let i = s as usize;
        if s == 0x89a8 {
            self.rotation_poll();
        }
        if s == 0x18 {
            // the flags live in it: compare 9, carry 10, overflow 11 (measured, re/cpu.md)
            return self.sprv[0x18] & !0xe00 | (self.f as u32) << 9 | (self.cy as u32) << 10 | (self.ov as u32) << 11;
        }
        if s == 0xf818 {
            self.psram_delays_read = true;
        }
        if s == 0xf860 {
            return if self.psram_started { 3 } else { 0 }; // the PSRAM's controller: ready
        }
        if self.stock.is_some() {
            if let Some(v) = self.stock_spr_read(s) {
                return v;
            }
        }
        if self.irq.is_some() {
            if let Some(v) = self.irq_spr_read(s) {
                return v;
            }
        }
        if self.slot_is_empty() && ((0x9880..=0x98a4).contains(&s) || s == 0x9280) {
            // 0 for a reply that did not come is invented, as in stock.rs
            return match s {
                0x9880 => self.sprv[i] | self.sd_empty,
                0x989c => 0,
                _ => self.sprv[i],
            };
        }
        if let Some(v) = self.timer_read(s) {
            return v; // timers 1 to 3 count for every program, polled or not
        }
        if self.lab.is_some() {
            if let Some(v) = self.lab_spr_read(s) {
                return v;
            }
        }
        if self.usb.is_some() {
            if let Some(v) = self.usb_spr_read(s) {
                return v;
            }
        }
        match s {
            // Measured on the camera for 1 and 3 (re/bootrom-hidden/history.jsonl, the traces of 0x100344): the read gives this number, and
            // vector 0x20 is taken at the next instruction. 0 and 2 read the same number (re/interrupts.md); that they fault too is
            // **inferred**. Not every number without a register does that: 0x0300 and 0x1c00 were read there with no fault (the sweep's
            // runs from 0x10032c and 0x1001e0), so any other number is storage here, and the log names it.
            0..=3 => {
                if self.log_once(70, s) {
                    elog!(self, "read of SPR {}: {:08x}, then vector 0x20, as on the camera", crate::regnames::Label(s), NO_REGISTER);
                }
                self.no_register = true;
                return NO_REGISTER;
            }
            0x9908 => return self.counter_now(),
            0x9804 => return ((self.now_ps() / TICK_PS) as u32) & 0x3fff,
            0x8008 => return self.pulled(s, self.screen_data()),
            0x8010 => return self.pulled(s, self.screen_lines()),
            0x8000 | 0x8004 | 0x800c => return self.pulled(s, self.sprv[i]),
            0xa804 => {
                self.lcd_poll();
                return (if self.dma_busy { 0 } else { 0x8000_0000 }) | (self.sprv[i] & 0x00ff_0000) | self.lcd_flags;
            }
            0xd014 | 0xd018 => {
                self.run_length_poll();
                return self.sprv[i];
            }
            0xc80c => {
                self.lcd_poll();
                return self.sprv[i];
            }
            // PMIC transfer never busy; the alarm; bit 21, external power (stock 0x0202aef4), with a computer on the cable
            0x88e0 => return self.sprv[i] & !(1 << 21 | 0xa) | self.alarm_poll() | (self.usb.is_some() as u32) << 21,
            0x88ec => return self.pmic_out as u32,
            // UART: transmitter idle, nothing received; with its clock stopped a byte never ends
            0x908c => return if self.clock_runs(Peripheral::Uart) { 2 } else { 0 },
            0x9088 => return 0,
            0x9084 => return 0,                     // write-only divider reads zero (board.h)
            0x9170 => {
                self.cycles += 1; // measured: 200 looks take 13.9 us, one cycle each more than the loop's instructions
                return self.adc_control();
            }
            0x480c => return self.idle_irq_number(),
            0x9178 => {
                self.adc_run();
                return self.sprv[i];
            }
            0x9248 => {
                self.spi_arrive(false);
                return self.spi_flags;
            }
            0x9114 => {
                self.mic_run();
                return self.sprv[i];
            }
            0x9150 => {
                self.audio_run();
                return self.a_status;
            }
            0x9158 => {
                self.audio_run();
                return if self.a_playing {
                    self.a_remaining
                } else if self.a_status & 4 != 0 {
                    7
                } else {
                    0
                };
            }
            0x915c => return self.sprv[i] & 0x7fff_ffff, // codec transaction never busy
            0xd804 => return self.sprv[i] | 8,           // USB PHY ready
            0x880c => return self.sprv[i],
            _ => {}
        }
        if (0xa000..=0xa0fc).contains(&s) {
            // USB core with no host: no interrupts, no bus reset, empty endpoints
            let offset = (s - 0xa000) / 4;
            return if self.usb_raw || matches!(offset, 0 | 1 | 6 | 7 | 8 | 9 | 0xb | 0xe) { self.sprv[i] } else { 0 };
        }
        if !known_storage(s, self.lab.is_some()) {
            if self.log_once(1, s) {
                elog!(self, "read of unmodelled SPR {}: returns the last value written, {:08x}", crate::regnames::Label(s), self.sprv[i]);
            }
        } else if self.verbose > 1 && self.log_once(6, s) {
            elog!(self, "read of storage-only SPR {} = {:08x}", crate::regnames::Label(s), self.sprv[i]);
        }
        self.sprv[i]
    }

    pub(crate) fn spr_write(&mut self, s: u32, v: u32) {
        self.spr_writes += 1;
        let s = s & 0xffff;
        let i = s as usize;
        let old = self.sprv[i];
        if self.guard_write(s, v) {
            return;
        }
        if s == 0xf800 {
            self.psram_control(v);
        }
        if self.rotation_write(s, v) || self.run_length_write(s, v) || self.dma_copy_write(s, v) || self.stock.is_some() && self.stock_spr_write(s, v) {
            self.lab_trace_write(s, old, v); // --wtrace also lists the writes stock mode handles itself
            return;
        }
        if self.slot_is_empty() && ((0x9880..=0x98a4).contains(&s) || s == 0x9280) {
            self.empty_slot_write(s, v);
            self.lab_trace_write(s, old, v);
            return;
        }
        if s == 0x18 && v & 6 != 0 && self.stock.is_none() && self.irq.is_none() {
            // the program lets interrupts in: irq.rs from here on. Without bit 14 too: the first one then goes to the BootROM (irq_deliver)
            self.irq = Some(Default::default());
        }
        if self.timer_write(s, v) {
            self.lab_trace_write(s, old, v);
            return;
        }
        if self.lab.is_some() && self.lab_spr_write(s, old, v) {
            return;
        }
        if self.usb.is_some() && self.usb_spr_write(s, v) {
            self.lab_trace_write(s, old, v);
            return;
        }
        match s {
            0x9900 => {
                // the free-running counter: 42 clears and starts it, 40 stops it (stock 0x0202939c); what the bits are is not known
                self.sprv[i] = v;
                match v {
                    0x42 => self.counter = (0, Some(self.cycles)),
                    0x40 | 0 => self.counter = (self.counter_now(), None), // 0: what the stock routine writes first
                    _ => {
                        if self.log_once(72, v) {
                            elog!(self, "free-running counter control {:x}: only 42 (clear and start) and 40 (stop) are known; nothing changes", v);
                        }
                    }
                }
                return;
            }
            0x9908 => {
                // measured on the camera: while it runs, the write changes nothing
                if self.counter.1.is_none() {
                    self.counter = (v, None);
                } else if self.log_once(84, 0) {
                    elog!(self, "FRC_CNT (9908) is written while the counter runs: not taken");
                }
                return;
            }
            0x8840 => {
                self.sprv[i] = v;
                // measured: 0 and 1 stop the CPU wherever its code is, 2 and 5 code in the PSRAM
                let psram = self.pc.wrapping_sub(crate::DDR_BASE) < crate::DDR_SIZE;
                let fatal = v & !old & if psram { 0x27 } else { 3 };
                if fatal != 0 {
                    elog!(self, "CLK_GAT0 (8840) bit {} set at pc={:08x}: the CPU stops",
                        fatal.trailing_zeros(), self.pc);
                    self.stop_reason = crate::STOP_FAULT;
                }
                return;
            }
            0x8858 => {
                // PLL1 control, written after the coefficient (clock_pair.S)
                self.sprv[i] = v;
                let hz = self.sprv[0x885c] / 2; // 0x112a8800 = 288000000 for 144 MHz, 0x0b71b000 = 192000000 for 96 MHz
                if (1_000_000..=400_000_000).contains(&hz) {
                    if hz != self.cpu_hz {
                        elog!(self, "PLL1: CPU clock {} Hz", hz);
                        self.audio_run();
                        self.set_cpu_hz(hz);
                        self.audio_rate_changed();
                    }
                } else {
                    elog!(self, "PLL1 coefficient {:08x} not understood: clock unchanged", self.sprv[0x885c]);
                }
                return;
            }
            0x880c => {
                // watchdog (sdk/src/watchdog.c)
                if v == 0x39 {
                    elog!(self, "watchdog control = 0x39: immediate reset");
                    self.stop_reason = STOP_WDT_RESET;
                } else if v == 0x5500 {
                    self.sprv[i] = 0;
                } else if (v & 0x70000) == 0x50000 {
                    self.sprv[i] = 0x18 | (v & 7);
                    self.wdt_fed_ps = self.now_ps();
                    self.wdt_fed_pc = self.pc;
                } else if self.log_once(19, v) {
                    elog!(self, "watchdog control write {:08x} not understood", v);
                }
                return;
            }
            0x88e0 => {
                if (v & 0x100) != 0 && (old & 0x100) == 0 {
                    self.pmic_phase = 0;
                }
                self.sprv[i] = v;
                return;
            }
            0x8010 => self.screen_by_hand(old, v),
            0x88e4 if v & 2 != 0 => self.alarm_pending = false,
            0x88ec => {
                self.pmic_byte(v & 255);
                return;
            }
            0x8874 => {
                // bit 8 set = panel reset line low (display_st7789.c panel_reset)
                self.sprv[i] = v;
                if (v & 0x100) != 0 && (old & 0x100) == 0 {
                    self.panel_hw_reset();
                }
                return;
            }
            0x9088 => {
                self.uart_put(v & 255);
                return;
            }
            0xc000 => {
                if v & !old & 0x40 != 0 && !self.jpeg_ready() {
                    self.sprv[i] = v;
                    return;
                }
                self.jpeg_control(v); // JPEG decoder (jpeg.rs)
                return;
            }
            0xc0a4 => {
                self.sprv[i] = v;
                // docs/hardware/soc/jpeg.md, "Encoding": 8, then 0x320. Nothing else was seen written there.
                if v != 8 && v != 800 && self.log_once(96, v) {
                    elog!(self, "JPEG: JPEG0_ELINECNT (c0a4) = {:x}: the reference has 8, then 320, written there to start an encoding and nothing else; stored only", v);
                }
                // decimal 800, as the stock encoder writes it (0x02032900, 0x02032b10)
                if v == 800 && self.sprv[0xc000] & 0x100 != 0 && self.jpeg_ready() {
                    self.jpeg_encode();
                }
                return;
            }
            0xc0b0 => {
                self.sprv[i] = v;
                self.sprv[0xc040] &= !v; // JPEG status, cleared by writing ones (0x02032408)
                return;
            }
            0x9100 | 0x9114 => {
                if s == 0x9100 && v & !old & 1 != 0 && !self.clocked(Peripheral::Sound) {
                    self.sprv[i] = v & !1; // no clock: nothing is recorded
                    return;
                }
                self.mic_write(s, v);
                return;
            }
            0x9170 => {
                self.adc_write_control(v);
                return;
            }
            0x9244 => {
                // The start bits (0 byte, 1 DMA) do not stay set: the BootROM starts transfers by read-modify-write
                // of this register (0x104ce0..0x104cf8), which would start every transfer twice otherwise. Inferred
                // from that code, not measured. The SDK never reads the register, so RAM launches are unaffected.
                self.sprv[i] = v & !3;
                self.spi_start(v);
                return;
            }
            0x9248 => {
                self.spi_flags = v;
                return;
            }
            0x9940 => {
                // A port the BootROM's start-up reads three words from (0x1039d0): it writes 0 here, waits for bit 3 of 0x9944, then reads this
                // register. The words are those of the one camera they were read on (its copies at on-chip 0x4fa4..0x4fac): 0, 0x43, 0xce000000,
                // in that order, again and again; with `--spr 9940=V` all three are V. INVENTED: the word is there at once.
                // Once bit 9 of 0x9944 is set, as the ROM leaves it, they read 0 (measured).
                if self.sprv[0x9944] & 0x200 != 0 {
                    self.sprv[i] = 0;
                } else if !self
                    .lab
                    .as_ref()
                    .is_some_and(|l| l.opt.spr.iter().any(|&(a, _)| a == 0x9940))
                {
                    self.sprv[i] = FACTORY_WORDS[self.factory_next as usize % 3];
                    self.factory_next = (self.factory_next + 1) % 3;
                }
                self.sprv[0x9944] |= 8;
                return;
            }
            0x9000 => {
                self.sprv[i] = v;
                if (v ^ old) & 0x4000 != 0 {
                    if self.stock.is_some() && v & 0x4000 != 0 {
                        self.stock_flash_deselect();
                    }
                    // a real chip drops the write enable latch when it has done a program or an erase
                    if matches!(self.flash_command, 0x02 | 0x20) && self.flash_count > 3 {
                        self.flash_wel = false;
                    }
                    self.flash_count = 0;
                }
                return;
            }
            0x914c => {
                self.audio_run();
                self.sprv[i] = v;
                if v == 8 && !self.clocked(Peripheral::Sound) {
                    return;
                }
                if v == 7 {
                    self.a_playing = false;
                    self.aq_count = 0;
                    self.a_remaining = 0;
                    self.a_status = 0;
                    self.a_position = 0;
                } else if v == 8 {
                    self.a_rate = self.codec_rate();
                    if self.verbose != 0 || self.log_once(94, self.a_rate) {
                        elog!(self, "sound: plays at {} samples a second (code {}, CPU clock {} Hz)", self.a_rate, self.codec[0] >> 4 & 15, self.cpu_hz);
                    }
                    self.a_playing = self.aq_count != 0;
                    self.a_status = 0;
                } else if self.log_once(20, v) {
                    elog!(self, "DAC command {:x} not understood", v);
                }
                return;
            }
            0x9158 => {
                self.audio_run();
                if v != 0 {
                    if self.aq_count < 4 {
                        self.dma_aligned("the loudspeaker's block", 0x9148, self.sprv[0x9148], 32);
                        self.aq[self.aq_count] = (self.sprv[0x9148], v);
                        self.aq_count += 1;
                        self.a_remaining = self.a_remaining.wrapping_add(v);
                    } else if self.log_once(21, self.pc) {
                        elog!(self, "DAC queue overflow");
                    }
                }
                return;
            }
            0x915c => {
                self.sprv[i] = v;
                let index = ((v >> 24) & 63) as usize;
                if v & 0x4000_0000 != 0 {
                    if index == 0 {
                        self.audio_run(); // what is due goes out at the old rate
                    }
                    self.codec[index] = v & 0xff_ffff;
                    if index == 0 {
                        self.audio_rate_changed();
                    }
                    // register 15: one of the filter's 27 coefficients, 0x800000 + (place << 18) + value
                    if index == 15 && v & 0x80_0000 != 0 && (v >> 18 & 31) < 27 {
                        self.filter[(v >> 18 & 31) as usize] = v & 0x3_ffff;
                    }
                } else {
                    self.sprv[0x9160] = self.codec[index];
                }
                return;
            }
            0xa800 => {
                self.sprv[i] = v;
                if v & 1 == 0 {
                    self.dma_busy = false;
                }
                if (v & 2) != 0 && (old & 2) == 0 && self.clocked(Peripheral::Screen) && self.clocked(Peripheral::Compositor) {
                    self.lcd_frame();
                }
                return;
            }
            0xa804 => {
                self.sprv[i] = v & 0x00ff_0000;
                self.lcd_flags &= !((v >> 8) & 0x9f);
                if v & 0x1000 != 0 {
                    // the TE event acknowledged: it comes again at the line's next rise, not for one from before
                    self.te_epoch = self.now_ps() / crate::panel::REFRESH_PS;
                    self.lab_te_seen();
                }
                return;
            }
            0xa858 => {
                if !self.clocked(Peripheral::Screen) {
                    return; // and a804 bit 31 never says that it went
                }
                // "busy" is never seen here: a byte is gone at once
                if self.routed_or_said(&SCREEN_PINS) {
                    let data = self.rs_is_data();
                    self.panel_byte(v & 255, data);
                }
                self.bytes_pio += 1;
                return;
            }
            0x2008 => {
                self.sprv[i] = v;
                self.icache.invalidate_all();
                if let Some(c) = self.contents.as_mut() {
                    // seen to work with the cache off (re/cpu.md); with it on: not tried, taken to do nothing
                    if self.sprv[0x2000] & 1 == 0 {
                        c.invalidate_code();
                    } else if self.log_once(44, self.pc) {
                        elog!(self, "the instruction cache is invalidated while it is on: does nothing (inferred)");
                    }
                }
                return;
            }
            0x1808 => {
                // empties the data cache, on or off: measured (docs/hardware/soc/cpu.md, "Caches")
                self.sprv[i] = v;
                self.dcache.invalidate_all();
                let lost = self.contents.as_mut().map_or(0, |c| c.empty_data());
                if lost != 0 && self.log_once(49, self.pc) {
                    elog!(self, "data cache emptied (DCACHE_08): {} changed lines are lost", lost);
                }
                return;
            }
            0x181c | 0x180c | 0x1814 | 0x1804 => {
                // without the caches' contents the RAM is always up to date, and only the time of the next accesses changes
                self.sprv[i] = v;
                if s != 0x181c && self.sprv[0x1800] & 1 == 0 {
                    return; // with the cache off a range command does nothing: measured for 0x180c
                }
                let lines = (self.sprv[0x181c] & 0xffff) + 1;
                if s == 0x1814 {
                    self.dcache.invalidate_range(v, lines);
                }
                let what = match s {
                    0x180c => crate::cache::Range::WriteBack,
                    0x1814 => crate::cache::Range::Flush,
                    0x1804 => crate::cache::Range::Invalidate,
                    _ => return,
                };
                let lost = self.contents.as_ref().filter(|_| s == 0x1804).and_then(|c| c.unwritten(v, lines * 16 - (v & 15)));
                if let (Some(at), true) = (lost, self.log_once(48, self.pc ^ lost.unwrap_or(0) >> 8)) {
                    elog!(self, "changed lines invalidated, not written back: {:08x} + {:x}, from {:08x} (r9={:08x})", v, lines * 16, at, self.r[9]);
                }
                if let Some(c) = self.contents.as_mut() {
                    c.range(what, v, lines, &mut self.ddr[..]);
                }
                return;
            }
            _ => {}
        }
        self.sprv[i] = v;
        if !known_storage(s, self.lab.is_some()) {
            if self.log_once(2, s) {
                elog!(self, "write to unmodelled SPR {} = {:08x}: stored only", crate::regnames::Label(s), v);
            }
        } else if self.verbose > 1 && self.log_once(7, s) {
            elog!(self, "write to storage-only SPR {} = {:08x}", crate::regnames::Label(s), v);
        }
    }
}
