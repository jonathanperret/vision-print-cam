//! What a peripheral needs outside its own registers before it does anything: its clock running, its pins routed. A peripheral that
//! lacks one does nothing here, and the log says once which and why.
//!
//! Where each rule comes from (docs/hardware/soc/clocks-power.md, gpio.md):
//! - the clock gates (0x8840, 0x8844; 1 stops the clock): measured on the camera, each bit closed
//!   in turn. A peripheral whose clock gate is closed does nothing, and loses what is written to
//!   its registers. Here they still keep it, and only what the peripheral would do is left out: a
//!   program that sets a peripheral up and then opens its clock gate passes here, and fails on the
//!   camera. Read from the stock firmware only: the PMIC's bus (17), bit 30 of the sound, bit 3 of
//!   0x8844.
//! - the resets (0x8880) are not judged: the stock firmware runs the rotation engine without ever setting its bit there, so either the
//!   register is not 0 at power-on (unknown; 0 here) or a 0 does not hold the peripheral.
//! - the pins: a pin mux field per function (0x8340, 0x8344, 0x8348), read from the stock firmware's table; the screen's was tried on the
//!   camera (with 0 the program drives the pins itself). The "peripheral" bit of each pin (0x8100 + 4 n) is set by every set-up that works on
//!   the camera, the BootROM's, the stock firmware's and ours: that the peripheral does not reach a pin without it is **inferred**. The direction
//!   (0x8040 + 4 n) is not judged: the BootROM reads the flash with PA8 as an input, the stock firmware with PA8 as an output.
use crate::{elog, Emu, Host};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Peripheral {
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
    Uart,
    I2c,
    Copy,
}

impl Peripheral {
    fn name(self) -> &'static str {
        match self {
            Peripheral::Compositor => "the compositor",
            Peripheral::Timer(1) => "timer 1",
            Peripheral::Timer(2) => "timer 2",
            Peripheral::Timer(3) => "timer 3",
            Peripheral::Timer(_) => "timer 0",
            Peripheral::PmicBus => "the bus to the PMIC",
            Peripheral::Flash => "the flash SPI",
            Peripheral::Sd => "the SD card controller",
            Peripheral::Sound => "the codec",
            Peripheral::Screen => "the screen controller",
            Peripheral::Capture => "the sensor input",
            Peripheral::Adc => "the ADC",
            Peripheral::Jpeg => "the JPEG peripheral",
            Peripheral::Usb => "the USB controller",
            Peripheral::RunLength => "the run-length encoder",
            Peripheral::Rotation => "the rotation engine",
            Peripheral::Uart => "the UART",
            Peripheral::I2c => "the I2C controller",
            Peripheral::Copy => "a DMA copy channel",
        }
    }
    /// The bits that stop its clock, in 0x8840 and in 0x8844.
    fn clock_gates(self) -> (u32, u32) {
        match self {
            Peripheral::Compositor => (1 << 7, 0),
            Peripheral::Timer(n) => (1 << (10 + n), 0),
            Peripheral::PmicBus => (1 << 17, 0),
            Peripheral::Flash => (1 << 20, 1 << 3),
            Peripheral::Sd => (1 << 22, 0),
            Peripheral::Sound => (1 << 24 | 1 << 30, 0),
            Peripheral::Screen => (1 << 25, 0),
            Peripheral::Capture => (1 << 27, 0),
            Peripheral::Adc => (1 << 29, 0),
            Peripheral::Jpeg => (1 << 31, 0),
            Peripheral::Usb => (0, 1 << 0),
            Peripheral::RunLength => (0, 1 << 1),
            Peripheral::Rotation => (0, 1 << 2),
            Peripheral::Uart => (1 << 19, 0),
            Peripheral::I2c => (1 << 14, 0),
            // channel 0 needs both; that the other two do is inferred
            Peripheral::Copy => (1 << 4 | 1 << 8, 0),
        }
    }
    fn index(self) -> u32 {
        match self {
            Peripheral::Compositor => 0,
            Peripheral::Timer(n) => 1 + (n & 3),
            Peripheral::PmicBus => 5,
            Peripheral::Flash => 6,
            Peripheral::Sd => 7,
            Peripheral::Sound => 8,
            Peripheral::Screen => 9,
            Peripheral::Capture => 11,
            Peripheral::Adc => 12,
            Peripheral::Jpeg => 13,
            Peripheral::Usb => 14,
            Peripheral::RunLength => 15,
            Peripheral::Rotation => 16,
            Peripheral::Uart => 17,
            Peripheral::I2c => 18,
            Peripheral::Copy => 19,
        }
    }
}

/// A function's pins: the pin mux's register, mask and value, then the pins the peripheral drives or reads, as a bank (0 = A) and a mask.
pub(crate) struct Pins {
    what: &'static str,
    mux: (usize, u32, u32),
    pins: &'static [(usize, u32)],
}
/// The UART's output on PA7 (pin mux 2 = 6), where the BootROM and the stock bootstrap put it.
pub(crate) const UART_PA7: Pins = Pins { what: "the UART's output", mux: (0x8340, 31 << 5, 6 << 5), pins: &[(0, 1 << 7)] };
/// The flash chip of this camera: PA8, PA10, PA11 (pin mux 5 = 1).
pub(crate) const FLASH_PINS: Pins = Pins { what: "the flash", mux: (0x8344, 3 << 20, 1 << 20), pins: &[(0, 0xd00)] };
/// The card with one data line: PA0, PA1, PA2 (pin mux 7 = 1).
pub(crate) const SD_PINS: Pins = Pins { what: "the SD card", mux: (0x8344, 1 << 16, 1 << 16), pins: &[(0, 7)] };
/// The I2C bus of the sensors: PD13 and PD15 (pin mux 0x8348 bits 2:0 = 3).
pub(crate) const I2C_PINS: Pins = Pins { what: "the I2C bus", mux: (0x8348, 7, 3), pins: &[(3, 0xa000)] };
/// The screen's bus: data PC5..12, write PE1, chip select PE4 (pin mux 16 = 13). PE2 and PE3 are not the peripheral's.
pub(crate) const SCREEN_PINS: Pins = Pins { what: "the screen", mux: (0x8348, 15 << 6, 13 << 6), pins: &[(2, 0x1fe0), (4, 0x12)] };

impl<H: Host> Emu<H> {
    /// Is the peripheral's clock running? Says once why not.
    pub(crate) fn clocked(&mut self, peripheral: Peripheral) -> bool {
        let (first, second) = peripheral.clock_gates();
        if self.sprv[0x8840] & first != 0 || self.sprv[0x8844] & second != 0 {
            if self.log_once(60, peripheral.index()) {
                let (register, bits) = if self.sprv[0x8840] & first != 0 { (0x8840, self.sprv[0x8840] & first) } else { (0x8844, self.sprv[0x8844] & second) };
                elog!(self, "{} is used with its clock stopped ({} bit {} set): it does nothing", peripheral.name(), crate::regnames::Label(register as u32), bits.trailing_zeros());
            }
            return false;
        }
        true
    }
    /// The same without a word: for what is asked all the time.
    pub(crate) fn clock_runs(&self, peripheral: Peripheral) -> bool {
        let (first, second) = peripheral.clock_gates();
        self.sprv[0x8840] & first == 0 && self.sprv[0x8844] & second == 0
    }
    /// A buffer given to a peripheral that fetches or stores its data itself, at an address off the multiple the reference gives for it. Only
    /// such multiples were tried on the camera, so what another address does is not known: the peripheral works here all the same, and the log
    /// says so once for each peripheral and address.
    pub(crate) fn dma_aligned(&mut self, what: &str, register: u32, address: u32, to: u32) {
        if address & (to - 1) != 0 && self.log_once(80, register) {
            elog!(self, "{} is given a buffer at {:08x} ({}), not a multiple of {}: only such multiples were tried on the camera; it works here all the same",
                what, address, crate::regnames::Label(register), to);
        }
    }
    /// Do the function's pins lead to its peripheral?
    pub(crate) fn routed(&self, pins: &Pins) -> bool {
        let (register, mask, value) = pins.mux;
        self.sprv[register] & mask == value && pins.pins.iter().all(|&(bank, mask)| self.sprv[0x8100 + 4 * bank] & mask == mask)
    }
    /// The same, and the log says once what is missing.
    pub(crate) fn routed_or_said(&mut self, pins: &Pins) -> bool {
        let routed = self.routed(pins);
        if !routed && self.log_once(62, pins.mux.0 as u32 ^ pins.mux.1) {
            let (register, mask, value) = pins.mux;
            if self.sprv[register] & mask != value {
                let shift = mask.trailing_zeros();
                elog!(self, "{} is used, but its pins are not routed ({} field at bit {} = {}, not {}): nothing reaches it", pins.what, crate::regnames::Label(register as u32), shift,
                    (self.sprv[register] & mask) >> shift, value >> shift);
            } else if let Some(&(bank, mask)) = pins.pins.iter().find(|&&(bank, mask)| self.sprv[0x8100 + 4 * bank] & mask != mask) {
                let register = 0x8100 + 4 * bank;
                elog!(self, "{} is used, but its pins are not given to the peripheral ({} = {:04x}, without {:04x}): nothing reaches it", pins.what, crate::regnames::Label(register as u32),
                    self.sprv[register], mask & !self.sprv[register]);
            }
        }
        routed
    }
}
