//! Emulator core for the Vision Print Camera 211646 (AppoTech JT5295): a port of the C emulator `emu/src` (cpu.c,
//! soc.c, panel.c and the launch part of main.c; retired and removed on 2026-12-21, it is in the Git history).
//! Behaviour, timing and log texts follow the C code line by line, which is how the two were compared; see
//! `../README.md` for where each modelled fact comes from. The experiments' bench models are in lab.rs.
//!
//! No platform code: everything that leaves the core (log lines, UART lines, audio samples) goes through [`Host`].
#![no_std]
extern crate alloc;

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

#[cfg(test)]
mod adc_tests;
#[cfg(test)]
mod bootrom_tests;
pub mod cache;
mod compositor;
#[cfg(test)]
mod compositor_tests;
#[cfg(test)]
mod wiring_tests;
mod cpu;
#[path = "../../../rust-sdk/kernel/src/elf.rs"]
mod elf;
pub mod guard;
mod jpeg;
mod mic;
mod irq;
pub mod lab;
pub mod launch;
mod panel;
pub mod regnames;
mod soc;
pub mod stock;
mod usbhost;
mod wiring;

pub use usbhost::{UsbLeave, UsbResults};
pub use panel::{PANEL_H, PANEL_W, VIEW_H, VIEW_W};

/// How [`Emu::flash_fault`]'s bit misbehaves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FlashFault {
    /// Programming does not clear it.
    WontClear,
    /// Erasing does not set it again.
    WontSet,
    /// Once programmed, it reads 0 and 1 by turns.
    Weak,
}

pub const DDR_BASE: u32 = 0x0200_0000;
pub const DDR_SIZE: u32 = 0x0040_0000;
/// The low 64 KiB of the chip's own addresses, kept as one array. Of them only [`SRAM_END`] and the USB controller's packets hold what is written.
pub const SRAM_SIZE: u32 = 0x0001_0000;
/// On-chip RAM is 0..0x4fff, 20 KiB: measured on the camera (re/cpu.md), where 0x5000 does not hold what is written.
pub const SRAM_END: u32 = 0x5000;
/// The USB controller's packets, 4 KiB (re/soc, another camera with this chip): plain memory here.
pub const USB_PACKETS: core::ops::Range<u32> = 0x8000..0x9000;
pub const ROM_BASE: u32 = 0x0010_0000;
pub const ROM_SIZE: u32 = 0x0001_0000;
/// The start of the BootROM that runs but reads as zeros (re/bootrom-hidden.md).
pub const ROM_HIDDEN: u32 = 0x400;
/// The camera's BootROM, in every emulator from the start: what loads read, and what the CPU fetches in its first KiB, which loads read as
/// zeros (dumps/README.md; third-party, not under this repository's licence).
pub static BOOTROM: &[u8; ROM_SIZE as usize] = include_bytes!("../../../dumps/bootrom.bin");
pub static BOOTROM_HIDDEN: &[u8; ROM_HIDDEN as usize] = include_bytes!("../../../dumps/bootrom-hidden.bin");
/// BootROM 0xCB helper: the instruction after its `l.jalr r6`.
pub const ROM_RETURN: u32 = 0x0010_2564;
/// BootROM loader entry the SDK jumps to (apx_bootrom).
pub const ROM_LOADER: u32 = 0x0010_385c;
/// A little below the loader's initial stack 0x4f6c (BootROM 0x104864).
pub const LOADER_SP: u32 = 0x0000_4f00;
/// One 32768 Hz reference tick in picoseconds.
pub const TICK_PS: u64 = 30_517_578;
pub const FLASH_SIZE: u32 = 0x0020_0000;

pub const RUNNING: u8 = 0;
pub const STOP_RETURN: u8 = 1;
pub const STOP_LOADER: u8 = 2;
pub const STOP_ROM: u8 = 3;
pub const STOP_FAULT: u8 = 4;
pub const STOP_WDT_RESET: u8 = 5;
pub const STOP_POWER_OFF: u8 = 6;
pub const STOP_QUIT: u8 = 7;
pub const STOP_WDT_EXPIRED: u8 = 8;
/// The sound filter's 27 coefficients as the stock firmware sets them (its table at RAM 0x0206a32c).
pub const STOCK_FILTER: [u16; 27] = [
    0x0034, 0x7f98, 0xc067, 0x0068, 0x7f2d, 0xc0cf, 0x00ce, 0x7e54, 0xc19c, 0x0196, 0x7c94, 0xc32d, 0x031a, 0x78d7, 0xc634, 0x0603, 0x704f, 0xcc06, 0x0a00,
    0x5eda, 0xd3ff, 0x11f1, 0x3287, 0xe3e2, 0x19a8, 0xe37a, 0xf350,
];
pub const STOP_REFUSED: u8 = 9;
pub const STOP_NO_RAM: u8 = 10;
pub const STOP_CPU: u8 = 11;
pub const STOP_NAMES: [&str; 12] = [
    "running",
    "the payload returned to the BootROM loader",
    "the image jumped to the BootROM loader entry",
    "execution entered the BootROM, and there is none",
    "CPU fault without a handler",
    "watchdog reset requested",
    "power-off sequence sent to the PMIC",
    "quit",
    "the watchdog expired: the camera would restart here",
    "the emulator refused a write that could damage the camera",
    "the CPU went to run code in the PSRAM, which nothing has started",
    "the CPU stopped, as the camera's does: there it stays so until the watchdog restarts it",
];

/// The seven keys and the ladder values a running image read on the real camera (AGENTS.md, logs/keys-165958.log).
pub const KEYS: [(&str, u32); 7] =
    [("POWER", 6), ("UP", 131), ("SHUTTER", 240), ("BACK", 514), ("M", 705), ("PRINT", 788), ("DOWN", 916)];
pub const ADC_IDLE: u32 = 1023;
/// The same keys read again on the camera, mean of about 153 readings each (test K1, 2026-12-23, `re/keys/README.md`; POWER is the
/// value of 2026-12-20, it was not part of K1). [`Ladder::OwnResistors`] uses these.
const KEYS_K1: [f64; 7] = [6.0, 131.4, 254.3, 513.8, 705.0, 787.0, 913.8];
/// The second camera, calibrated on 2026-12-25 (POWER is the first camera's: the calibration does not ask for it).
const KEYS_SECOND: [f64; 7] = [6.0, 133.0, 254.0, 512.0, 705.0, 787.1, 915.0];

/// Index into [`KEYS`] for a camera key name, case ignored.
pub fn key_index(name: &str) -> Option<usize> {
    KEYS.iter().position(|(n, _)| n.eq_ignore_ascii_case(name))
}

/// What the core hands to its front end.
pub trait Host {
    /// A log line of the emulator itself (`[emu <time> pc=<pc>] <message>` in the C emulator).
    fn log(&mut self, now_ps: u64, pc: u32, message: fmt::Arguments);
    /// One line of the image's UART console, without the line end.
    fn uart_line(&mut self, now_ps: u64, line: &[u8]);
    /// DAC output: 16-bit mono samples at `rate` Hz, a continuous stream from emulated time 0 (silence when idle).
    fn audio(&mut self, samples: &[i16], rate: u32);
    /// A line of one of the bench models' traces (lab.rs), without the line end. Ignored unless a front end wants it.
    fn lab_line(&mut self, _kind: lab::Trace, _line: &str) {}
}

/// What several keys held at once read. Measured on the camera on 2026-12-23 (test K1, `re/keys/README.md`): own resistors.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Ladder {
    /// One key at a time: a scripted press wins, then the key pressed last. Not what the camera does; the recorded DOOM session
    /// uses it, and the web page for programs that expect one key at a time.
    LastKey,
    /// Each key has its own resistor to ground against one pull-up: conductances add. As on the camera.
    #[default]
    OwnResistors,
    /// The keys tap one chain of resistors: the lowest key hides the others. Not this camera.
    Chain,
}
impl Ladder {
    pub fn from_name(name: &str) -> Option<Ladder> {
        Some(match name {
            "last" => Ladder::LastKey,
            "own" => Ladder::OwnResistors,
            "chain" => Ladder::Chain,
            _ => return None,
        })
    }
}

/// Which presses bounce: the contact closes, opens again from [`BOUNCE`].0 to [`BOUNCE`].1 seconds after the press, and stays closed.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Bounce {
    /// 1 press in 27, as recorded on the second camera (2 of 54; no release did). Which ones is **invented**: drawn from the time of the press.
    #[default]
    Measured,
    Always,
    Never,
}
impl Bounce {
    pub fn from_name(name: &str) -> Option<Bounce> {
        Some(match name {
            "measured" => Bounce::Measured,
            "always" => Bounce::Always,
            "never" => Bounce::Never,
            _ => return None,
        })
    }
}
/// The two recorded bounces were open for one reading, 61 us apart, the fourth and the fifth after the press (`re/keys/settling.csv`); settled within 0.3 ms.
const BOUNCE: (f64, f64) = (200e-6, 260e-6);

/// Scripted and held keys on the one ladder.
#[derive(Default)]
pub struct Keys {
    /// (from, until, key index), emulated seconds.
    pub script: Vec<(f64, f64, usize)>,
    pub held: Vec<usize>,
    pub ladder: Ladder,
    /// Counts of noise either way on a key's value, changing every millisecond (INVENTED; 0 = none).
    pub noise: u32,
    /// What the single keys read instead of [`KEYS_K1`], in the order of [`KEYS`]: a camera with other resistors ([`Ladder::OwnResistors`]).
    pub values: Option<[f64; KEYS.len()]>,
    pub bounce: Bounce,
    /// When each held key was pressed.
    since: [f64; KEYS.len()],
}
impl Keys {
    /// The single keys' values of one of the two cameras measured, `first` or `second`.
    pub fn set_camera(&mut self, name: &str) -> bool {
        self.values = match name {
            "first" => None,
            "second" => Some(KEYS_SECOND),
            _ => return false,
        };
        true
    }
    /// What key `key` alone reads, from now on.
    pub fn set_value(&mut self, key: usize, value: f64) {
        self.values.get_or_insert(KEYS_K1)[key] = value;
    }
    pub fn press(&mut self, key: usize) {
        self.release(key);
        if self.held.len() < KEYS.len() {
            self.held.push(key);
            self.since[key] = f64::INFINITY; // the coming slice
        }
    }
    pub fn release(&mut self, key: usize) {
        self.held.retain(|&k| k != key);
    }
    fn closed(&self, pressed: f64, t: f64) -> bool {
        let bounces = match self.bounce {
            Bounce::Always => true,
            Bounce::Never => false,
            Bounce::Measured => ((pressed * 1e6) as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 32 & 0xffff < 0x10000 / 27,
        };
        !(bounces && (pressed + BOUNCE.0..pressed + BOUNCE.1).contains(&t))
    }
    /// Gives the emulator the ladder for the coming slice, every change at its own time. Before each slice.
    pub fn drive<H: Host>(&mut self, emu: &mut Emu<H>) {
        let now = emu.now();
        self.held.iter().for_each(|&k| self.since[k] = self.since[k].min(now));
        let end = now + 2e-3; // longer than any slice
        let held = self.held.iter().map(|&k| self.since[k]);
        let mut times: Vec<f64> = (self.script.iter().flat_map(|&(at, until, _)| [at, until, at + BOUNCE.0, at + BOUNCE.1]))
            .chain(held.flat_map(|at| [at + BOUNCE.0, at + BOUNCE.1]))
            .filter(|&t| t > now && t < end)
            .collect();
        if self.noise != 0 {
            let ms = (now * 1000.0) as u32;
            times.extend([(ms + 1) as f64 / 1000.0, (ms + 2) as f64 / 1000.0]);
        }
        times.sort_by(f64::total_cmp);
        let mut wave = vec![(emu.now_ps(), self.adc_at(now))];
        wave.extend(times.iter().map(|&t| ((t * 1e12) as u64, self.adc_at(t))));
        emu.set_key_wave(&wave);
    }
    /// The ladder value at emulated time `t` (seconds), as `schedule()` of the C emulator picks it.
    pub fn adc_at(&self, t: f64) -> u32 {
        let value = match self.ladder {
            Ladder::LastKey => self.last_key(t),
            _ => self.together(t),
        };
        if self.noise == 0 {
            return value;
        }
        let h = ((t * 1000.0) as u32).wrapping_mul(0x9e37_79b1);
        let n = (h ^ h >> 15) % (2 * self.noise + 1);
        (value + n).saturating_sub(self.noise).min(ADC_IDLE)
    }
    fn together(&self, t: f64) -> u32 {
        let mut down = [false; KEYS.len()];
        for &(at, until, k) in &self.script {
            down[k] |= t >= at && t < until && self.closed(at, t);
        }
        for &k in &self.held {
            down[k] |= self.closed(self.since[k], t);
        }
        match self.ladder {
            Ladder::Chain => KEYS.iter().zip(down).filter(|(_, d)| *d).map(|((_, v), _)| *v).min().unwrap_or(ADC_IDLE),
            _ => {
                let g: f64 = self.values.unwrap_or(KEYS_K1).iter().zip(down).filter(|(_, d)| *d).map(|(v, _)| ADC_IDLE as f64 / v - 1.0).sum();
                (ADC_IDLE as f64 / (1.0 + g) + 0.5) as u32
            }
        }
    }
    fn last_key(&self, t: f64) -> u32 {
        let mut key = None;
        for &(at, until, k) in &self.script {
            if t >= at && t < until {
                key = Some(k);
            }
        }
        if key.is_none() {
            key = self.held.last().copied();
        }
        match key {
            Some(k) => self.values.map_or(KEYS[k].1, |v| (v[k] + 0.5) as u32),
            None => ADC_IDLE,
        }
    }
}

pub(crate) const ONCE_SLOTS: usize = 8192;

pub(crate) enum Region {
    Ddr,
    Sram,
    Rom,
    /// Stock mode only: on-chip addresses from SRAM_SIZE up (see stock.rs).
    Extra,
}

pub struct Emu<H: Host> {
    pub host: H,
    /// 0 quiet, 1 `-v`, 2 `-vv` of the C emulator.
    pub verbose: u8,

    // cpu.c
    pub r: [u32; 32],
    pub pc: u32,
    pub(crate) f: bool,
    pub(crate) cy: bool,
    /// The overflow bit, SPR 0x18 bit 11.
    pub(crate) ov: bool,
    pub cycles: u64,
    pub(crate) mac: i64,
    /// The address of the last `l.lwa`, until an `l.swa`.
    pub(crate) reserved: u32,
    pub(crate) icache: cpu::Cache,
    /// When there is one, the PC is added each time the CPU goes to another 16-byte line of code in RAM: what the code cache is asked for.
    pub code_trace: Option<Vec<u32>>,
    pub(crate) dcache: cpu::Cache,
    /// What the caches hold (cache.rs); `None`: the CPU sees the RAM.
    pub(crate) contents: Option<Box<cache::Contents>>,
    pub(crate) memory: (u64, u64, u32),
    pub(crate) ddr: Box<[u8; DDR_SIZE as usize]>,
    /// The PSRAM answers: its controller (0xf800..) was started. True for a program launched into RAM, which finds that done.
    pub(crate) psram_started: bool,
    /// 0xf818 was read: the step of the PSRAM's start that sets its delays.
    pub(crate) psram_delays_read: bool,
    /// Which of the three factory words the port at 0x9940 gives next.
    pub(crate) factory_next: u8,
    pub(crate) sram: Box<[u8; SRAM_SIZE as usize]>,
    pub(crate) rom: Box<[u8; ROM_SIZE as usize]>,
    /// What the CPU fetches in the first KiB of the BootROM, which loads do not see.
    pub(crate) rom_hidden: [u32; ROM_HIDDEN as usize / 4],
    pub stop_reason: u8,
    once: Box<[u64; ONCE_SLOTS]>,
    /// Bytes read from the BootROM area by the image (it reads zero after `remove_rom`).
    pub rom_reads: u64,
    /// How many times the image read and wrote a peripheral register.
    pub spr_reads: u64,
    pub spr_writes: u64,

    // soc.c
    pub(crate) sprv: Box<[u32; 0x10000]>,
    pub cpu_hz: u32,
    pub frames_dma: u64,
    pub bytes_pio: u64,
    pub(crate) base_ps: u64,
    pub(crate) base_cycles: u64,
    pub(crate) period_ps: u32,
    pub(crate) pmic: [u8; 256],
    pub(crate) pmic_address: u8,
    pub(crate) pmic_out: u8,
    pub(crate) pmic_phase: u32,
    /// The PMIC's clock (its count at the start of the emulation) and memory.
    pub(crate) rtc: u32,
    pub(crate) alarm_at: u32,
    pub(crate) alarm_set: bool,
    pub(crate) alarm_pending: bool,
    pub(crate) pmic_ram: [u8; 16],
    pub(crate) pmic_ram_at: u8,
    pub(crate) key_wave: Vec<(u64, u32)>,
    pub(crate) adc_running: bool,
    pub(crate) adc_start_ps: u64,
    /// Of the conversion under way, or of the last one.
    pub(crate) adc_end_ps: u64,
    pub(crate) lcd_flags: u32,
    pub(crate) dma_busy: bool,
    pub(crate) dma_done_ps: u64,
    /// The run-length encoder at 0xd000: when it is done, and what its state becomes.
    pub(crate) run_length_done_ps: Option<(u64, u32)>,
    /// When the rotation engine's job ends.
    pub(crate) rotation_done_ps: Option<u64>,
    /// SPI flash contents. `None` reads as erased (ff) and is only allocated if the image programs or erases.
    pub(crate) flash: Option<Vec<u8>>,
    pub(crate) flash_written: bool,
    /// What the flash chip answers to command 9f.
    pub flash_id: [u8; 3],
    pub(crate) flash_address: u32,
    pub(crate) spi_flags: u32,
    /// The block on its way from the flash: when it is there, where it goes, its bytes.
    pub(crate) spi_block: Option<(u64, u32, alloc::vec::Vec<u8>)>,
    pub(crate) flash_command: u32,
    pub(crate) flash_count: u32,
    pub(crate) flash_wel: bool,
    /// The chip's status registers 1 and 2 (commands 05 and 35), bit 1 of the first aside, which is the write enable latch.
    pub flash_status: [u8; 2],
    /// The chip takes no program and no erase, and says nothing of it.
    pub flash_locked: bool,
    /// One bit of the flash that misbehaves: address, bit, how.
    pub flash_fault: Option<(u32, u8, FlashFault)>,
    /// How long the flash chip stays busy after a sector erase and after a page program, in ps (0: not at all), and until when it is.
    pub flash_times: (u64, u64),
    pub(crate) flash_busy_until: u64,
    /// The time until the flash is ready passes at the first look at its status: the CPU does not spend it on looking.
    pub flash_skip: bool,
    pub(crate) flash_fault_reads: u32,
    /// Bytes exchanged with the SPI flash while it was selected.
    pub flash_bytes: u64,
    pub(crate) aq: [(u32, u32); 4],
    pub(crate) aq_count: usize,
    pub(crate) a_position: u32,
    pub(crate) a_remaining: u32,
    pub(crate) a_status: u32,
    pub(crate) codec: [u32; 64],
    pub(crate) a_rate: u32,
    pub(crate) a_playing: bool,
    pub(crate) a_time_ps: u64,
    pub(crate) uart_line: [u8; 256],
    pub(crate) uart_n: usize,
    /// The UART's rate as the log last gave it (0: not yet).
    pub(crate) uart_rate: u32,
    /// The BootROM has read a sector to look for a header in it, and has not yet started it or passed it over.
    pub(crate) rom_looks: bool,
    /// Only text that leaves the chip by a pin is shown (`--uart-pin`); else all that the UART sends, on a pin or not.
    pub uart_pin_only: bool,
    /// The codec's filter, its 27 coefficients (register 15).
    pub(crate) filter: [u32; 27],
    /// The register just read is one whose read faults: vector 0x20 at the next instruction.
    pub(crate) no_register: bool,
    /// The TE event: which period of the panel's was seen last.
    pub(crate) te_epoch: u64,
    /// The free-running counter (0x9900..0x9908): the count when it was last set or stopped, and the cycle it runs from, if it runs.
    pub(crate) counter: (u32, Option<u64>),

    /// Refuses writes that could damage the camera (guard.rs).
    pub guard: guard::Guard,
    /// The watchdog stops the emulator when nothing feeds it (`--no-watchdog` clears this).
    pub watchdog: bool,
    /// When and from where the watchdog was last fed or enabled.
    pub(crate) wdt_fed_ps: u64,
    pub(crate) wdt_fed_pc: u32,

    // panel.c
    pub(crate) panel: panel::Panel,

    /// Stock-firmware mode (stock.rs): all of the BootROM runs, its USB loader included.
    pub rom_exec: bool,
    /// There is a BootROM: not after `remove_rom`.
    pub(crate) rom_loaded: bool,
    /// Tests only: another instruction at one address of the hidden KiB, to show what a word decides.
    #[cfg(test)]
    pub(crate) hidden_word: Option<(u32, u32)>,
    /// USB core registers read back what was last stored in them: a test (`fuzz/`) plays the controller. Off otherwise.
    pub usb_raw: bool,
    /// Stock-firmware mode: the extra peripheral models of stock.rs are consulted first. `None` for RAM launches,
    /// which then behave exactly as the C emulator.
    pub(crate) stock: Option<Box<stock::Stock>>,
    pub(crate) mic: mic::Mic,
    /// On-chip memory from SRAM_SIZE up to stock::EXTRA_END: the JPEG peripheral's tables at 0x66000.
    pub(crate) extra: Vec<u8>,
    /// With the `watch` feature: stores into [lo, hi) are logged once per PC.
    pub watch: (u32, u32),
    /// Bench models of the experiments (lab.rs). `None`: the plain emulator.
    pub(crate) lab: Option<Box<lab::Lab>>,
    /// The card controller's status bits while the slot is empty (soc.rs, `empty_slot_write`).
    pub(crate) sd_empty: u32,
    /// Interrupts for RAM images (bench option IRQ, irq.rs).
    pub(crate) irq: Option<Box<irq::Irq>>,
    /// Timers 1 to 3 of a program in RAM (irq.rs); the stock firmware's are in stock.rs.
    pub(crate) timers: [irq::Timer; 4],
    /// A USB host on the cable (`--usb`, usbhost.rs).
    pub(crate) usb: Option<Box<usbhost::UsbHost>>,
}

fn boxed<T: Clone, const N: usize>(value: T) -> Box<[T; N]> {
    match vec![value; N].into_boxed_slice().try_into() {
        Ok(b) => b,
        Err(_) => unreachable!(),
    }
}

macro_rules! elog {
    ($emu:expr, $($arg:tt)*) => {{
        let (now, pc) = ($emu.now_ps(), $emu.pc);
        $emu.host.log(now, pc, format_args!($($arg)*));
    }};
}
pub(crate) use elog;

impl<H: Host> Emu<H> {
    /// `cpu_init()` followed by `soc_init()`: zeroed memory, the registers the BootROM loader hands over.
    pub fn new(host: H) -> Self {
        let mut emu = Emu {
            host,
            verbose: 0,
            r: [0; 32],
            pc: 0,
            f: false,
            cy: false,
            ov: false,
            cycles: 0,
            mac: 0,
            reserved: u32::MAX,
            icache: cpu::Cache::new(),
            code_trace: None,
            dcache: cpu::Cache::new(),
            contents: None,
            memory: (0, 0, 0),
            ddr: boxed(0u8),
            psram_started: true,
            psram_delays_read: false,
            factory_next: 0,
            sram: boxed(0u8),
            rom: boxed(0u8),
            rom_hidden: [0; ROM_HIDDEN as usize / 4],
            stop_reason: RUNNING,
            once: boxed(0u64),
            rom_reads: 0,
            spr_reads: 0,
            spr_writes: 0,
            sprv: {
                let mut v = boxed(0u32);
                v[..3].fill(0x6580_3200); // SPR 0..2, read on the camera (re/interrupts.md, I6)
                v
            },
            cpu_hz: 0,
            frames_dma: 0,
            bytes_pio: 0,
            base_ps: 0,
            base_cycles: 0,
            period_ps: 0,
            pmic: [0; 256],
            pmic_address: 0,
            pmic_out: 0,
            pmic_phase: 0,
            rtc: 0,
            alarm_at: 0,
            alarm_set: false,
            alarm_pending: false,
            pmic_ram: [0; 16],
            pmic_ram_at: 0,
            key_wave: Vec::new(),
            adc_running: false,
            adc_start_ps: 0,
            adc_end_ps: 0,
            lcd_flags: 0x10,
            dma_busy: false,
            dma_done_ps: 0,
            run_length_done_ps: None,
            rotation_done_ps: None,
            flash: None,
            flash_written: false,
            flash_id: soc::JEDEC,
            flash_address: 0,
            spi_flags: 0,
            spi_block: None,
            flash_command: 0,
            flash_count: 0,
            flash_wel: false,
            flash_status: [0; 2],
            flash_locked: false,
            flash_fault: None,
            flash_times: (0, 0),
            flash_busy_until: 0,
            flash_skip: false,
            flash_fault_reads: 0,
            flash_bytes: 0,
            aq: [(0, 0); 4],
            aq_count: 0,
            a_position: 0,
            a_remaining: 0,
            a_status: 0,
            codec: [0; 64],
            a_rate: 16000,
            a_playing: false,
            a_time_ps: 0,
            uart_line: [0; 256],
            uart_n: 0,
            uart_rate: 0,
            rom_looks: false,
            uart_pin_only: false,
            filter: [0; 27],
            no_register: false,
            te_epoch: 0,
            counter: (0, None),
            guard: guard::Guard::default(),
            watchdog: true,
            wdt_fed_ps: 0,
            wdt_fed_pc: 0,
            panel: panel::Panel::new(),
            rom_exec: false,
            #[cfg(test)]
            hidden_word: None,
            rom_loaded: false,
            usb_raw: false,
            stock: None,
            mic: Default::default(),
            extra: vec![0; (stock::EXTRA_END - SRAM_SIZE) as usize],
            watch: (0, 0),
            lab: None,
            sd_empty: 0,
            irq: None,
            timers: Default::default(),
            usb: None,
        };
        emu.soc_init();
        emu.panel.stock_left();
        emu.load_rom(BOOTROM, BOOTROM_HIDDEN);
        emu
    }

    /// 1 the first time this (kind, address) is seen. Same fixed table as the C emulator: silent once it is full.
    pub(crate) fn log_once(&mut self, kind: u32, address: u32) -> bool {
        let key = ((kind as u64 + 1) << 32) | address as u64;
        let mut i = ((key.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 51) as usize) % ONCE_SLOTS;
        for _ in 0..ONCE_SLOTS {
            if self.once[i] == key {
                return false;
            }
            if self.once[i] == 0 {
                self.once[i] = key;
                return true;
            }
            i = (i + 1) % ONCE_SLOTS;
        }
        false
    }

    /// `mem_ptr()`: where `n` bytes at `a` live, or `None` outside the modelled memory. The BootROM is read-only.
    pub(crate) fn locate(&self, a: u32, n: u32, writing: bool) -> Option<(Region, usize)> {
        let o = a.wrapping_sub(DDR_BASE);
        if o < DDR_SIZE && n <= DDR_SIZE - o {
            return self.psram_started.then_some((Region::Ddr, o as usize));
        }
        if a < SRAM_SIZE && n <= SRAM_SIZE - a {
            // Above the on-chip RAM nothing holds what is written but the USB controller's packets; it all reads 0 (what it reads on the camera
            // is not known but for 0x9000 and above, 0 on another camera).
            let holds = a + n <= SRAM_END || (a >= USB_PACKETS.start && a + n <= USB_PACKETS.end);
            return (holds || !writing).then_some((Region::Sram, a as usize));
        }
        let o = a.wrapping_sub(ROM_BASE);
        if !writing && o < ROM_SIZE && n <= ROM_SIZE - o {
            return Some((Region::Rom, o as usize));
        }
        let o = a.wrapping_sub(SRAM_SIZE) as usize;
        if o < self.extra.len() && n as usize <= self.extra.len() - o {
            return Some((Region::Extra, o));
        }
        None
    }
    /// Read access to `n` bytes of memory at `a`.
    pub fn mem(&self, a: u32, n: u32) -> Option<&[u8]> {
        let (region, o) = self.locate(a, n, false)?;
        let n = n as usize;
        Some(match region {
            Region::Ddr => &self.ddr[o..o + n],
            Region::Sram => &self.sram[o..o + n],
            Region::Rom => &self.rom[o..o + n],
            Region::Extra => &self.extra[o..o + n],
        })
    }
    /// Write access to `n` bytes of RAM at `a`.
    pub fn mem_mut(&mut self, a: u32, n: u32) -> Option<&mut [u8]> {
        let (region, o) = self.locate(a, n, true)?;
        let n = n as usize;
        match region {
            Region::Ddr => Some(&mut self.ddr[o..o + n]),
            Region::Sram => Some(&mut self.sram[o..o + n]),
            Region::Rom => None,
            Region::Extra => Some(&mut self.extra[o..o + n]),
        }
    }
    /// The caches hold their contents from now on, empty.
    pub fn enable_cache_contents(&mut self) {
        self.contents = Some(Box::new(cache::Contents::EMPTY));
    }
    /// Memory as the CPU sees it: what it stored and is still in the data cache included.
    pub fn mem_seen(&self, a: u32, n: u32) -> Option<Vec<u8>> {
        let mut bytes = self.mem(a, n)?.to_vec();
        if let (Some(c), true) = (&self.contents, a >= DDR_BASE) {
            c.overlay(a, &mut bytes);
        }
        Some(bytes)
    }
    /// A DMA is about to read the RAM here: is something the program stored still in the data cache?
    pub(crate) fn dma_reads(&mut self, what: &str, a: u32, n: u32) {
        if let Some(at) = self.contents.as_ref().and_then(|c| c.unwritten(a, n)) {
            if self.log_once(47, at >> 8) {
                elog!(self, "NOT WRITTEN BACK: {} reads {:08x} + {:x}, and {:08x} is still in the data cache", what, a, n, at);
            }
        }
    }
    /// Before a program is loaded: the RAM and the caches as the running stock firmware (`before`) leaves them. The BootROM's loader touches no
    /// cache register (none in its dump), so the caches are still on.
    pub fn launched_from(&mut self, before: &Emu<H>) {
        self.ddr = before.ddr.clone();
        self.contents = before.contents.clone();
        for s in [0x1800, 0x1808, 0x2000] {
            self.sprv[s] = before.sprv[s];
        }
        if let Some((code, data, changed)) = self.contents.as_ref().map(|c| c.held()) {
            elog!(self, "launched from the running firmware: {} code lines of its own, {} data lines, {} of these not in the RAM", code, data, changed);
        }
    }
    /// A piece of a program put in RAM as the loader does: by stores, through the data cache if it is on (**inferred**). False when outside the memory.
    pub fn upload(&mut self, a: u32, bytes: &[u8]) -> bool {
        let cached = self.sprv[0x1800] & 1 != 0 && a >= DDR_BASE;
        if self.mem(a, bytes.len() as u32).is_none() {
            return false;
        }
        match self.contents.as_mut().filter(|_| cached) {
            Some(c) => {
                for (i, b) in bytes.iter().enumerate() {
                    c.store(a + i as u32, core::slice::from_ref(b), &mut self.ddr[..]);
                }
                // tools/ramlaunch.py reads the piece back, then 8 KB from the RAM's start before the jump: all of it has reached the RAM by then
                for at in (a..a + bytes.len() as u32).chain(DDR_BASE..DDR_BASE + 0x2000).step_by(16) {
                    c.load(at & !15, 4, &mut self.ddr[..]);
                }
            }
            None => {
                if let Some(to) = self.mem_mut(a, bytes.len() as u32) {
                    to.copy_from_slice(bytes);
                }
            }
        }
        true
    }
    /// The whole 4 MiB of DDR RAM.
    pub fn ddr(&self) -> &[u8] {
        &self.ddr[..]
    }
    pub fn ddr_mut(&mut self) -> &mut [u8] {
        &mut self.ddr[..]
    }

    /// Another BootROM than the camera's, which is there from the start: `data`, 64 KiB at 0x100000, is what loads read; `hidden`, what the CPU
    /// fetches in the first KiB.
    pub fn load_rom(&mut self, data: &[u8], hidden: &[u8]) {
        self.remove_rom();
        self.rom_loaded = true;
        let n = data.len().min(ROM_SIZE as usize);
        self.rom[..n].copy_from_slice(&data[..n]);
        for (word, b) in self.rom_hidden.iter_mut().zip(hidden.chunks_exact(4)) {
            *word = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        }
    }
    /// No BootROM: its area reads zero, and a jump there stops the emulator.
    pub fn remove_rom(&mut self) {
        self.rom_loaded = false;
        self.rom.fill(0);
        self.rom_hidden.fill(0);
    }
    /// The SPI flash contents (2 MiB). Without it the flash reads ff. Never written back anywhere.
    pub fn load_flash(&mut self, data: &[u8]) {
        let mut flash = vec![0xffu8; FLASH_SIZE as usize];
        let n = data.len().min(flash.len());
        flash[..n].copy_from_slice(&data[..n]);
        self.flash = Some(flash);
    }
    /// The flash as it is now, and whether the image programmed or erased anything. None: no flash image was loaded or written.
    pub fn flash_image(&self) -> Option<(&[u8], bool)> {
        self.flash.as_deref().map(|f| (f, self.flash_written))
    }

    /// The BootROM's 0xCB helper (0x102530): r3 = the command's address argument, r9 = the instruction after its
    /// `l.jalr`, on the loader's stack.
    pub fn enter(&mut self, entry: u32, parameter: u32) {
        self.r = [0; 32];
        self.r[1] = LOADER_SP;
        self.r[3] = parameter;
        self.r[6] = entry;
        self.r[9] = ROM_RETURN;
        self.pc = entry;
        self.stop_reason = RUNNING;
    }

    /// Emulated time since the start, in picoseconds.
    #[inline]
    pub fn now_ps(&self) -> u64 {
        self.base_ps + (self.cycles - self.base_cycles) * self.period_ps as u64
    }
    /// Lets time pass in which the CPU does nothing: for a program that only waits. What goes by the time catches up at its next look.
    pub fn pass(&mut self, ps: u64) {
        self.base_ps += ps;
    }
    /// Emulated time since the start, in seconds.
    pub fn now(&self) -> f64 {
        self.now_ps() as f64 / 1e12
    }

    /// One slice of the C emulator's `advance()`: a millisecond of CPU at the current clock, then the audio service.
    /// Set the keys with [`Keys::drive`] before each slice.
    pub fn step_slice(&mut self) {
        let end = self.cycles + (self.cpu_hz / 1000) as u64;
        if self.irq.is_some() {
            self.irq_slice(end);
        } else {
            self.run(end);
        }
        self.service();
        self.watchdog_poll();
        self.guard_poll();
        if self.stock.is_some() {
            self.stock_service();
        }
    }

    /// [`Emu::step_slice`] in `parts` pieces, calling `sample` with the PC after each (profiling).
    pub fn step_slice_sampled(&mut self, parts: u32, mut sample: impl FnMut(u32)) {
        let start = self.cycles;
        let total = (self.cpu_hz / 1000) as u64;
        for k in 1..=parts as u64 {
            self.run(start + total * k / parts as u64);
            sample(self.pc);
        }
        self.service();
        self.watchdog_poll();
        self.guard_poll();
        if self.stock.is_some() {
            self.stock_service();
        }
    }

    /// A little-endian word of emulated memory (debugging); 0 outside memory.
    pub fn peek32(&self, addr: u32) -> u32 {
        self.mem(addr, 4).map_or(0, |m| u32::from_le_bytes([m[0], m[1], m[2], m[3]]))
    }
    /// A special register's stored value, without the side effects of a read or a write (debugging, `fuzz/`).
    pub fn spr_peek(&self, s: u16) -> u32 {
        self.sprv[s as usize]
    }
    pub fn spr_poke(&mut self, s: u16, v: u32) {
        self.sprv[s as usize] = v;
    }
    /// [`Emu::step_slice`] one instruction at a time, calling `hook` with the emulator before each (debugging: PC traces).
    /// Slow (a few times slower than a plain slice).
    pub fn step_slice_hooked(&mut self, mut hook: impl FnMut(&Emu<H>)) {
        let end = self.cycles + (self.cpu_hz / 1000) as u64;
        while self.cycles < end && self.stop_reason == RUNNING {
            hook(self);
            self.run(self.cycles + 1);
        }
        self.service();
        self.watchdog_poll();
        self.guard_poll();
        if self.stock.is_some() {
            self.stock_service();
        }
    }

    /// The picture as 0xAARRGGBB words, VIEW_W x VIEW_H, as seen with the camera held normally. Black unless the
    /// panel is awake, on and lit.
    pub fn render_argb(&self, out: &mut [u32]) {
        self.panel.render(self.backlight(), |i, r, g, b| out[i] = 0xff00_0000 | r << 16 | g << 8 | b);
    }
    /// The same picture as bytes R, G, B, A (what a canvas `ImageData` wants).
    pub fn render_rgba(&self, out: &mut [u8]) {
        self.panel.render(self.backlight(), |i, r, g, b| {
            out[i * 4..i * 4 + 4].copy_from_slice(&[r as u8, g as u8, b as u8, 255]);
        });
    }

    /// FNV-1a over the DDR RAM, for comparing runs.
    pub fn hash_ram(&self) -> u64 {
        fnv1a(&self.ddr[..])
    }
    /// FNV-1a over the 32 registers as little-endian words.
    pub fn hash_regs(&self) -> u64 {
        let mut h = FNV_INIT;
        for r in self.r {
            h = fnv1a_more(h, &r.to_le_bytes());
        }
        h
    }
    /// FNV-1a over the rendered picture as little-endian 0xAARRGGBB words.
    pub fn hash_picture(&self) -> u64 {
        let mut h = FNV_INIT;
        self.panel.render(self.backlight(), |_, r, g, b| h = fnv1a_more(h, &[b as u8, g as u8, r as u8, 255]));
        h
    }
    pub fn panel_pixels(&self) -> u64 {
        self.panel.pixels
    }
}

pub const FNV_INIT: u64 = 0xcbf2_9ce4_8422_2325;
pub fn fnv1a_more(mut h: u64, data: &[u8]) -> u64 {
    for &b in data {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}
pub fn fnv1a(data: &[u8]) -> u64 {
    fnv1a_more(FNV_INIT, data)
}

#[cfg(test)]
mod watchdog_tests {
    use super::*;
    struct Silent;
    impl Host for Silent {
        fn log(&mut self, _: u64, _: u32, _: fmt::Arguments) {}
        fn uart_line(&mut self, _: u64, _: &[u8]) {}
        fn audio(&mut self, _: &[i16], _: u32) {}
    }
    /// Writes `control` to the watchdog (nothing if None), then spins for up to `seconds`, most of the time until `quiet` left out; the time it
    /// stopped at, if it did.
    fn spin(control: Option<u32>, seconds: f64, quiet: f64, watchdog: bool) -> Option<f64> {
        let mut e = Emu::new(Silent);
        e.watchdog = watchdog;
        let mut code = vec![];
        if let Some(v) = control {
            code.extend([0x1860_0000 | v >> 16, 0xa863_0000 | v & 0xffff, 0xc220_180c]); // l.movhi r3; l.ori r3; l.mtspr r0,r3,0x880c
        }
        code.push(0); // l.j to itself
        let bytes: Vec<u8> = code.iter().flat_map(|w: &u32| w.to_le_bytes()).collect();
        e.mem_mut(DDR_BASE, bytes.len() as u32).unwrap().copy_from_slice(&bytes);
        e.enter(DDR_BASE, 0);
        while e.stop_reason == RUNNING && e.now() < seconds {
            e.step_slice();
            if e.now() < quiet {
                e.pass(20_000_000_000);
            }
        }
        (e.stop_reason == STOP_WDT_EXPIRED).then(|| e.now())
    }
    #[test]
    fn expires_after_the_measured_periods() {
        for (control, period) in [(None, 1.7968), (Some(0x5_0003), 0.1124), (Some(0x5_0004), 0.4495), (Some(0x5_001d), 1.7968), (Some(0x5_0006), 7.1852), (Some(0x5_0007), 28.7409)] {
            let at = spin(control, 40.0, period - 0.1, true).expect("expires");
            assert!((at - period).abs() < 0.003, "{control:x?}: {at}, expected {period}");
        }
    }
    #[test]
    fn stays_quiet_when_disabled_or_never_timed() {
        assert_eq!(spin(Some(0x5500), 10.0, 9.0, true), None);
        assert_eq!(spin(Some(0x5_0002), 10.0, 9.0, true), None);
        assert_eq!(spin(None, 10.0, 9.0, false), None);
    }
}

#[cfg(test)]
mod ladder_tests {
    use super::*;
    /// Every pair and triple read on the camera (test K1, `re/keys/README.md`), in counts.
    #[test]
    fn own_resistors_read_as_on_the_camera() {
        let measured: [(&[&str], f64); 18] = [
            (&["UP", "SHUTTER"], 94.1), (&["UP", "BACK"], 116.3), (&["UP", "M"], 124.2), (&["UP", "PRINT"], 126.5), (&["UP", "DOWN"], 129.4),
            (&["SHUTTER", "BACK"], 203.1), (&["SHUTTER", "M"], 227.6), (&["SHUTTER", "PRINT"], 235.8), (&["SHUTTER", "DOWN"], 247.2),
            (&["BACK", "M"], 418.2), (&["BACK", "PRINT"], 445.9), (&["BACK", "DOWN"], 483.6), (&["M", "PRINT"], 583.5), (&["M", "DOWN"], 650.8),
            (&["PRINT", "DOWN"], 719.6), (&["BACK", "M", "PRINT"], 371.8), (&["BACK", "M", "DOWN"], 398.4), (&["BACK", "PRINT", "DOWN"], 423.4),
        ];
        for (names, value) in measured {
            let mut keys = Keys::default();
            names.iter().for_each(|n| keys.press(key_index(n).unwrap()));
            let read = keys.adc_at(0.0) as f64;
            assert!((read - value).abs() <= 3.0, "{names:?}: {read}, measured {value}");
        }
        assert_eq!(Keys::default().adc_at(0.0), ADC_IDLE);
    }
}
