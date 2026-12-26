//! What a block needs outside its own registers before it does anything: its clock running, its pins routed. A block that
//! lacks one does nothing here, and the log says once which and why.
//!
//! Where each rule comes from (docs/hardware/soc/clocks-power.md, gpio.md):
//! - the clock gates (0x8840, 0x8844; 1 stops the clock): their bits are read from the stock firmware's code, which opens a gate before it
//!   uses a block and closes them before it switches off. That a block whose gate is closed does nothing is **inferred** from that; it was
//!   never tried on the camera. Here its registers still keep what is written to them, and only what the block would do is left out: a
//!   program that sets a block up and then opens its gate passes, which the camera may not allow.
//! - the resets (0x8880) are not judged: the stock firmware runs the rotation engine without ever setting its bit there, so either the
//!   register is not 0 at power-on (unknown; 0 here) or a 0 does not hold the block.
//! - the pins: a selector field per function (0x8340, 0x8344, 0x8348), read from the stock firmware's table; the screen's was tried on the
//!   camera (with 0 the program drives the pins itself). The "peripheral" bit of each pin (0x8100 + 4 n) is set by every set-up that works on
//!   the camera, the BootROM's, the stock firmware's and ours: that the block does not reach a pin without it is **inferred**. The direction
//!   (0x8040 + 4 n) is not judged: the BootROM reads the flash with PA8 as an input, the stock firmware with PA8 as an output.
use crate::{elog, Emu, Host};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Block {
    Compositor,
    Timer(u32),
    PmicBus,
    Flash,
    Sd,
    Sound,
    Screen,
    Capture,
    Adc,
    Jpeg,
    Usb,
    RunLength,
    Rotation,
}

impl Block {
    fn name(self) -> &'static str {
        match self {
            Block::Compositor => "the compositor",
            Block::Timer(1) => "timer 1",
            Block::Timer(2) => "timer 2",
            Block::Timer(3) => "timer 3",
            Block::Timer(_) => "timer 0",
            Block::PmicBus => "the bus to the PMIC",
            Block::Flash => "the flash SPI",
            Block::Sd => "the SD card controller",
            Block::Sound => "the sound converter",
            Block::Screen => "the screen controller",
            Block::Capture => "the sensor input",
            Block::Adc => "the ADC",
            Block::Jpeg => "the JPEG block",
            Block::Usb => "the USB controller",
            Block::RunLength => "the run-length encoder",
            Block::Rotation => "the rotation engine",
        }
    }
    /// The bits that stop its clock, in 0x8840 and in 0x8844.
    fn gates(self) -> (u32, u32) {
        match self {
            Block::Compositor => (1 << 7, 0),
            Block::Timer(n) => (1 << (10 + n), 0),
            Block::PmicBus => (1 << 17, 0),
            Block::Flash => (1 << 20, 1 << 3),
            Block::Sd => (1 << 22, 0),
            Block::Sound => (1 << 24 | 1 << 30, 0),
            Block::Screen => (1 << 25, 0),
            Block::Capture => (1 << 27, 0),
            Block::Adc => (1 << 29, 0),
            Block::Jpeg => (1 << 31, 0),
            Block::Usb => (0, 1 << 0),
            Block::RunLength => (0, 1 << 1),
            Block::Rotation => (0, 1 << 2),
        }
    }
    fn index(self) -> u32 {
        match self {
            Block::Compositor => 0,
            Block::Timer(n) => 1 + (n & 3),
            Block::PmicBus => 5,
            Block::Flash => 6,
            Block::Sd => 7,
            Block::Sound => 8,
            Block::Screen => 9,
            Block::Capture => 11,
            Block::Adc => 12,
            Block::Jpeg => 13,
            Block::Usb => 14,
            Block::RunLength => 15,
            Block::Rotation => 16,
        }
    }
}

/// A function's pins: the selector's register, mask and value, then the pins the block drives or reads, as a bank (0 = A) and a mask.
pub(crate) struct Pins {
    what: &'static str,
    selector: (usize, u32, u32),
    pins: &'static [(usize, u32)],
}
/// The UART's output on PA7 (selector 2 = 6), where the BootROM and the stock bootstrap put it.
pub(crate) const UART_PA7: Pins = Pins { what: "the UART's output", selector: (0x8340, 31 << 5, 6 << 5), pins: &[(0, 1 << 7)] };
/// The flash chip of this camera: PA8, PA10, PA11 (selector 5 = 1).
pub(crate) const FLASH_PINS: Pins = Pins { what: "the flash", selector: (0x8344, 3 << 20, 1 << 20), pins: &[(0, 0xd00)] };
/// The card with one data line: PA0, PA1, PA2 (selector 7 = 1).
pub(crate) const SD_PINS: Pins = Pins { what: "the SD card", selector: (0x8344, 1 << 16, 1 << 16), pins: &[(0, 7)] };
/// The I2C bus of the sensors: PD13 and PD15 (selector 0x8348 bits 2:0 = 3).
pub(crate) const I2C_PINS: Pins = Pins { what: "the I2C bus", selector: (0x8348, 7, 3), pins: &[(3, 0xa000)] };
/// The screen's bus: data PC5..12, write PE1, chip select PE4 (selector 16 = 13). PE2 and PE3 are not the block's.
pub(crate) const SCREEN_PINS: Pins = Pins { what: "the screen", selector: (0x8348, 15 << 6, 13 << 6), pins: &[(2, 0x1fe0), (4, 0x12)] };

impl<H: Host> Emu<H> {
    /// Is the block's clock running? Says once why not.
    pub(crate) fn clocked(&mut self, block: Block) -> bool {
        let (first, second) = block.gates();
        if self.sprv[0x8840] & first != 0 || self.sprv[0x8844] & second != 0 {
            if self.log_once(60, block.index()) {
                let (register, bits) = if self.sprv[0x8840] & first != 0 { (0x8840, self.sprv[0x8840] & first) } else { (0x8844, self.sprv[0x8844] & second) };
                elog!(self, "{} is used with its clock stopped ({:04x} bit {} set): it does nothing", block.name(), register, bits.trailing_zeros());
            }
            return false;
        }
        true
    }
    /// The same without a word: for what is asked all the time.
    pub(crate) fn clock_runs(&self, block: Block) -> bool {
        let (first, second) = block.gates();
        self.sprv[0x8840] & first == 0 && self.sprv[0x8844] & second == 0
    }
    /// A buffer given to a block that fetches or stores its data itself, at an address off the multiple the reference gives for it. Only
    /// such multiples were tried on the camera, so what another address does is not known: the block works here all the same, and the log
    /// says so once for each block and address.
    pub(crate) fn dma_aligned(&mut self, what: &str, register: u32, address: u32, to: u32) {
        if address & (to - 1) != 0 && self.log_once(80, register) {
            elog!(self, "{} is given a buffer at {:08x} ({:04x}), not a multiple of {}: only such multiples were tried on the camera; it works here all the same",
                what, address, register, to);
        }
    }
    /// Do the function's pins lead to its block?
    pub(crate) fn routed(&self, pins: &Pins) -> bool {
        let (register, mask, value) = pins.selector;
        self.sprv[register] & mask == value && pins.pins.iter().all(|&(bank, mask)| self.sprv[0x8100 + 4 * bank] & mask == mask)
    }
    /// The same, and the log says once what is missing.
    pub(crate) fn routed_or_said(&mut self, pins: &Pins) -> bool {
        let routed = self.routed(pins);
        if !routed && self.log_once(62, pins.selector.0 as u32 ^ pins.selector.1) {
            let (register, mask, value) = pins.selector;
            if self.sprv[register] & mask != value {
                let shift = mask.trailing_zeros();
                elog!(self, "{} is used, but its pins are not routed ({:04x} field at bit {} = {}, not {}): nothing reaches it", pins.what, register, shift,
                    (self.sprv[register] & mask) >> shift, value >> shift);
            } else if let Some(&(bank, mask)) = pins.pins.iter().find(|&&(bank, mask)| self.sprv[0x8100 + 4 * bank] & mask != mask) {
                let register = 0x8100 + 4 * bank;
                elog!(self, "{} is used, but its pins are not given to the block ({:04x} = {:04x}, without {:04x}): nothing reaches it", pins.what, register,
                    self.sprv[register], mask & !self.sprv[register]);
            }
        }
        routed
    }
}
