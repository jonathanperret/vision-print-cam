//! NV3030B panel, 240 x 320, on the 8-bit MCU bus: the MIPI-DCS subset the images use (port of the retired C emulator's emu/src/panel.c).
//! Memory is kept in the panel's own coordinates. MADCTL as on the ST7789 the SDK driver was written for: MV
//! exchanges column and row, then MX mirrors the 240 axis and MY the 320 axis.
use crate::{elog, Emu, Host};
use alloc::boxed::Box;

pub const PANEL_W: usize = 240;
pub const PANEL_H: usize = 320;
pub const VIEW_W: usize = 320;
pub const VIEW_H: usize = 240;

pub(crate) struct Panel {
    gram: Box<[u16; PANEL_W * PANEL_H]>,
    command: u32,
    count: u32,
    madctl: u32,
    colmod: u32,
    inverted: bool,
    display_on: bool,
    sleeping: bool,
    /// Commands 34 and 35: the tearing line pulses.
    tearing: bool,
    xs: u32,
    xe: u32,
    ys: u32,
    ye: u32,
    col: u32,
    row: u32,
    pixel_byte: u32,
    pixel: u32,
    args: [u8; 4],
    pub pixels: u64,
    /// Pixels not written since the last reset, and whether each has been: the picture of whatever ran before.
    old: usize,
    written: Box<[bool; PANEL_W * PANEL_H]>,
    lit: bool,
    /// A maker's command came since the reset. True at the start: a program launched into RAM finds the panel set up by the stock firmware.
    set_up: bool,
}

impl Panel {
    pub fn new() -> Self {
        let mut panel = Panel {
            gram: crate::boxed(0u16),
            command: 0,
            count: 0,
            madctl: 0,
            colmod: 0x55,
            inverted: false,
            display_on: false,
            sleeping: true,
            tearing: false,
            xs: 0,
            xe: PANEL_W as u32 - 1,
            ys: 0,
            ye: PANEL_H as u32 - 1,
            col: 0,
            row: 0,
            pixel_byte: 0,
            pixel: 0,
            args: [0; 4],
            pixels: 0,
            old: PANEL_W * PANEL_H,
            written: crate::boxed(false),
            lit: false,
            set_up: true,
        };
        // Stripes, magenta and green, in place of the unknown picture a real panel holds: a program that lights the screen before
        // drawing on all of it shows them.
        for (i, p) in panel.gram.iter_mut().enumerate() {
            *p = if (i % PANEL_W + i / PANEL_W) / 16 % 2 == 0 { 0xf81f } else { 0x07e0 };
        }
        panel
    }
    /// The memory keeps its picture (assumed: seen as flashes of the last program's picture on the camera, 2026-12-24; not measured).
    fn hw_reset(&mut self) {
        self.old = PANEL_W * PANEL_H;
        self.written.fill(false);
        self.lit = false;
        self.set_up = false;
        self.command = 0;
        self.count = 0;
        self.madctl = 0;
        self.inverted = false;
        self.display_on = false;
        self.sleeping = true;
        self.tearing = false;
        self.colmod = 0x66;
        self.xs = 0;
        self.ys = 0;
        self.xe = PANEL_W as u32 - 1;
        self.ye = PANEL_H as u32 - 1;
    }
    #[inline]
    fn put_pixel(&mut self, mut value: u32) {
        let (mut px, mut py) = if self.madctl & 0x20 != 0 { (self.row, self.col) } else { (self.col, self.row) };
        if self.madctl & 0x40 != 0 {
            px = (PANEL_W as u32 - 1).wrapping_sub(px);
        }
        if self.madctl & 0x80 != 0 {
            py = (PANEL_H as u32 - 1).wrapping_sub(py);
        }
        if self.madctl & 0x08 != 0 {
            value = (value & 0x07e0) | (value >> 11) | ((value & 31) << 11); // BGR
        }
        if px < PANEL_W as u32 && py < PANEL_H as u32 {
            let at = py as usize * PANEL_W + px as usize;
            self.gram[at] = value as u16;
            if !self.written[at] {
                self.written[at] = true;
                self.old -= 1;
            }
        }
        self.pixels += 1;
        self.col = self.col.wrapping_add(1);
        if self.col > self.xe {
            self.col = self.xs;
            self.row = self.row.wrapping_add(1);
            if self.row > self.ye {
                self.row = self.ys;
            }
        }
    }
    /// The picture as seen with the camera held normally: view (x, y) is panel (y, 319 - x).
    pub fn render(&self, backlight: bool, mut put: impl FnMut(usize, u32, u32, u32)) {
        let lit = backlight && self.display_on && !self.sleeping;
        for y in 0..VIEW_H {
            for x in 0..VIEW_W {
                let mut p = self.gram[(PANEL_H - 1 - x) * PANEL_W + y] as u32;
                if self.inverted {
                    p ^= 0xffff;
                }
                let (mut r, mut g, mut b) = ((p >> 11) & 31, (p >> 5) & 63, p & 31);
                r = r << 3 | r >> 2;
                g = g << 2 | g >> 4;
                b = b << 3 | b >> 2;
                if lit {
                    put(y * VIEW_W + x, r, g, b);
                } else {
                    put(y * VIEW_W + x, 0, 0, 0);
                }
            }
        }
    }
}

impl<H: Host> Emu<H> {
    /// After the backlight, the display or its sleep was switched: says when the screen comes on with an old picture on it.
    pub(crate) fn panel_light(&mut self) {
        let lit = self.backlight() && self.panel.display_on && !self.panel.sleeping;
        if lit && !self.panel.lit && self.panel.old != 0 {
            elog!(self, "panel: lit with an old picture on {} of {} pixels", self.panel.old, PANEL_W * PANEL_H);
        }
        self.panel.lit = lit;
    }
    pub(crate) fn panel_hw_reset(&mut self) {
        if self.backlight() {
            elog!(self, "panel: reset with the backlight on");
        }
        self.panel.hw_reset();
        if self.verbose != 0 {
            elog!(self, "panel: hardware reset");
        }
    }

    /// A data byte on the fast path (frames): no logging can happen here.
    #[inline]
    pub(crate) fn panel_data(&mut self, value: u32) {
        let p = &mut self.panel;
        match p.command {
            0x2c | 0x3c => {
                p.pixel = p.pixel << 8 | value;
                p.pixel_byte += 1;
                if (p.colmod & 7) == 6 {
                    // 18 bit: three bytes, six bits each in the top of the byte
                    if p.pixel_byte == 3 {
                        let v = ((p.pixel >> 19) & 31) << 11 | ((p.pixel >> 10) & 63) << 5 | ((p.pixel >> 3) & 31);
                        p.put_pixel(v);
                        p.pixel_byte = 0;
                        p.pixel = 0;
                    }
                } else if p.pixel_byte == 2 {
                    let v = p.pixel & 0xffff;
                    p.put_pixel(v);
                    p.pixel_byte = 0;
                    p.pixel = 0;
                }
            }
            _ => self.panel_parameter(value),
        }
    }
    fn panel_parameter(&mut self, value: u32) {
        let p = &mut self.panel;
        match p.command {
            0x2a | 0x2b => {
                if p.count < 4 {
                    p.args[p.count as usize] = value as u8;
                }
                p.count = p.count.wrapping_add(1);
                if p.count == 4 {
                    let first = (p.args[0] as u32) << 8 | p.args[1] as u32;
                    let last = (p.args[2] as u32) << 8 | p.args[3] as u32;
                    if p.command == 0x2a {
                        p.xs = first;
                        p.xe = last;
                    } else {
                        p.ys = first;
                        p.ye = last;
                    }
                }
            }
            0x36 => p.madctl = value,
            0x3a => {
                p.colmod = value;
                if (value & 7) != 5 && (value & 7) != 6 && self.log_once(31, value) {
                    elog!(self, "panel: pixel format {:02x} not modelled (16 bit assumed)", value);
                }
            }
            _ => {} // parameters of vendor commands
        }
    }

    /// What the panel's memory holds, in its own order.
    #[cfg(test)]
    pub(crate) fn panel_at(&self, x: usize, y: usize) -> u16 {
        self.panel.gram[y * PANEL_W + x]
    }
    pub(crate) fn panel_byte(&mut self, value: u32, is_data: bool) {
        let value = value & 255;
        if is_data {
            return self.panel_data(value);
        }
        self.panel.command = value;
        self.panel.count = 0;
        match value {
            0x01 => self.panel_hw_reset(),
            0x10 => self.panel.sleeping = true,
            0x11 => self.panel.sleeping = false,
            0x20 => self.panel.inverted = false,
            0x21 => self.panel.inverted = true,
            0x28 => self.panel.display_on = false,
            0x29 => self.panel.display_on = true,
            0x2c => {
                self.panel.col = self.panel.xs;
                self.panel.row = self.panel.ys;
                self.panel.pixel_byte = 0;
                self.panel.pixel = 0;
            }
            0x3c => {
                self.panel.pixel_byte = 0;
                self.panel.pixel = 0;
            }
            0x34 => self.panel.tearing = false,
            0x35 => self.panel.tearing = true,
            0x2a | 0x2b | 0x36 | 0x3a | 0x00 => {}
            _ => {
                self.panel.set_up = true;
                if self.verbose > 1 && self.log_once(30, value) {
                    elog!(self, "panel: command {:02x} accepted and ignored (vendor set-up)", value);
                }
            }
        }
        // The maker's set-up (voltages, gamma: the stock table's first 25 commands) does nothing here. What the real panel shows without it
        // after a reset is not known: the log says that it was left out.
        if value == 0x29 && !self.panel.set_up && self.log_once(77, 0) {
            elog!(self, "panel: switched on (29) after a reset with none of the maker's set-up commands: what the camera's panel shows then is not known; here the picture is as with them");
        }
        if matches!(value, 0x10 | 0x11 | 0x28 | 0x29) {
            self.panel_light();
        }
    }
}

// ---- the panel's lines as pins: docs/hardware/camera/board.md, screen.md
const WRITE: u32 = 1 << 1; // PE1
const DATA_LINE: u32 = 1 << 2; // PE2
pub(crate) const TEARING: u32 = 1 << 3; // PE3
const SELECT: u32 = 1 << 4; // PE4
const BUS: u32 = 0x1fe0; // PC5..12
pub(crate) const REFRESH_PS: u64 = 624 * crate::TICK_PS;
/// The datasheet gives 1.0 to 1.3 ms.
const PULSE_PS: u64 = 1_100_000_000;

impl<H: Host> Emu<H> {
    /// The panel sends tearing pulses.
    pub(crate) fn tearing_on(&self) -> bool {
        self.panel.tearing && !self.panel.sleeping
    }
    /// The pins of bank E as read: PE3 is the panel's.
    pub(crate) fn screen_lines(&self) -> u32 {
        let now = self.now_ps();
        let since = match (&self.stock, &self.lab) {
            (Some(stock), _) => now.saturating_sub(stock.last_te_ps()),
            (_, Some(lab)) if lab.opt.te_ms > 0.0 => now % (lab.opt.te_ms * 1e9) as u64,
            _ => now % REFRESH_PS,
        };
        let level = self.sprv[0x8010];
        if self.sprv[0x8050] & TEARING == 0 {
            level
        } else if self.tearing_on() && since < PULSE_PS {
            level | TEARING
        } else {
            level & !TEARING
        }
    }
    /// The pins of bank C as read. The panel never drives its data lines, no known pin being its read line: those that are inputs follow their pulls.
    pub(crate) fn screen_data(&self) -> u32 {
        let floating = self.sprv[0x8048] & BUS;
        let (up, down) = (self.sprv[0x8088] & floating, self.sprv[0x80c8] & floating);
        self.sprv[0x8008] & !down | up
    }
    /// A write to the levels of bank E: with the screen's pins the program's own, the panel takes a byte when PE1 rises while PE4 is low.
    pub(crate) fn screen_by_hand(&mut self, old: u32, new: u32) {
        let lines = WRITE | DATA_LINE | SELECT;
        let ours = self.sprv[0x8348] & 0x3c0 == 0 && self.sprv[0x8110] & lines == 0 && self.sprv[0x8050] & lines == 0;
        if ours && new & !old & WRITE != 0 && new & SELECT == 0 {
            let value = self.screen_data() >> 5 & 255;
            self.panel_byte(value, new & DATA_LINE != 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;
    struct Silent;
    impl Host for Silent {
        fn log(&mut self, _: u64, _: u32, _: core::fmt::Arguments) {}
        fn uart_line(&mut self, _: u64, _: &[u8]) {}
        fn audio(&mut self, _: &[i16], _: u32) {}
    }
    /// The screen's pins made the program's, the panel awake with its tearing line on.
    fn by_hand() -> Emu<Silent> {
        let mut e = Emu::new(Silent);
        e.watchdog = false;
        e.mem_mut(crate::DDR_BASE, 4).unwrap().fill(0); // l.j to itself
        e.enter(crate::DDR_BASE, 0);
        e.panel_byte(0x11, false);
        e.panel_byte(0x35, false);
        for (s, v) in [(0x8348, 0), (0x8110, 0), (0x8108, 0), (0x8050, TEARING), (0x8048, 0), (0x8010, WRITE | SELECT)] {
            e.spr_poke(s, v);
        }
        e
    }
    /// A command with one of PE1 and PE4 pulsed, the other held.
    fn command(e: &mut Emu<Silent>, value: u32, pulsed: u32, held: u32) {
        e.spr_write(0x8008, value << 5);
        for lines in [pulsed | held, held, pulsed | held, WRITE | SELECT] {
            e.spr_write(0x8010, lines);
        }
    }
    fn changes(e: &mut Emu<Silent>) -> usize {
        let levels: Vec<u32> = (0..100)
            .map(|_| {
                e.step_slice();
                e.spr_read(0x8010) & TEARING
            })
            .collect();
        levels.windows(2).filter(|w| w[0] != w[1]).count()
    }
    /// As on the camera: ten changes of the line in 100 ms, and only PE1 pulsed with PE4 low writes.
    #[test]
    fn obeys_by_hand() {
        for (pulsed, held, obeys) in [(WRITE, 0, true), (WRITE, SELECT, false), (SELECT, WRITE, false), (SELECT, 0, false)] {
            let mut e = by_hand();
            assert!((9..=12).contains(&changes(&mut e)));
            command(&mut e, 0x34, pulsed, held);
            assert_eq!(changes(&mut e) == 0, obeys, "{pulsed:x} pulsed, {held:x} high");
            command(&mut e, 0x35, pulsed, held);
            assert!(changes(&mut e) >= 9);
        }
    }
    #[test]
    fn the_controller_keeps_its_pins() {
        let mut e = by_hand();
        e.spr_poke(0x8348, 13 << 6);
        command(&mut e, 0x34, WRITE, 0);
        assert!(e.tearing_on());
    }
    #[test]
    fn answers_nothing() {
        let mut e = by_hand();
        command(&mut e, 0x04, WRITE, 0);
        e.spr_write(0x8048, BUS);
        e.spr_write(0x8088, BUS);
        assert_eq!(e.spr_read(0x8008) & BUS, BUS);
        e.spr_write(0x8088, 0);
        e.spr_write(0x80c8, BUS);
        assert_eq!(e.spr_read(0x8008) & BUS, 0);
    }
}
