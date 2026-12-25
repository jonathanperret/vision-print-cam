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
        self.command = 0;
        self.count = 0;
        self.madctl = 0;
        self.inverted = false;
        self.display_on = false;
        self.sleeping = true;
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
            0x2a | 0x2b | 0x36 | 0x3a | 0x35 | 0x34 | 0x00 => {}
            _ => {
                if self.verbose > 1 && self.log_once(30, value) {
                    elog!(self, "panel: command {:02x} accepted and ignored (vendor set-up)", value);
                }
            }
        }
        if matches!(value, 0x10 | 0x11 | 0x28 | 0x29) {
            self.panel_light();
        }
    }
}
