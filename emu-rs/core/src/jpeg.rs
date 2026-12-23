//! The JPEG decoder block at 0xc000..0xc148, for stock-firmware mode: a baseline decode done in one go when the image
//! starts it.
//!
//! What the registers mean comes from appotech-sdk/research/jpeg.md and src/jpeg.c (verified there on the Action Vision)
//! and from this camera's driver, which writes the same ones (re/stock-211646.dis 0x02031c80..0x02032570):
//!   c000 bit 6 starts the job, bit 16 selects 4:2:2 instead of 4:2:0; c00c source size (w << 16 | h); c010/c014 output Y and
//!   VU planes; c020 entropy-coded data (word address), c02c its first bit; c034 restart interval; c04c the tables of each
//!   component; c078 output size; c0c0 source width << 16 | output pitch; on-chip memory 0x66400: two quantizers in zigzag
//!   order, then for DC0 DC1 AC0 AC1 the first code of each length, the count of shorter codes, and the symbols.
//! Completion: c040 bit 6 and interrupt line 22 (handler 0x02032320), cleared through c0b0.
//! INVENTED: that the job takes no time, nearest-pixel scaling (the chip filters), a pitch field of 0 meaning the output width,
//! 0xc040 bit 5 for data that does not decode (the handler records bits 5, 8, 12 and 13 as errors), and that c004 (set only when
//! the output is a quarter of the source) changes nothing.
use crate::{elog, Emu, Host};
use alloc::vec::Vec;

pub const TABLES: u32 = 0x0006_6400;
const TABLES_BYTES: u32 = 796;

const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43,
    36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];
/// cos((2 x + 1) u pi / 16) * c(u) / 2 * 8192, c(0) = 1/sqrt(2): rows u, columns x.
static BASIS: [[i32; 8]; 8] = [
    [2896, 2896, 2896, 2896, 2896, 2896, 2896, 2896],
    [4017, 3406, 2276, 799, -799, -2276, -3406, -4017],
    [3784, 1567, -1567, -3784, -3784, -1567, 1567, 3784],
    [3406, -799, -4017, -2276, 2276, 4017, 799, -3406],
    [2896, -2896, -2896, 2896, 2896, -2896, -2896, 2896],
    [2276, -4017, 799, 3406, -3406, -799, 4017, -2276],
    [1567, -3784, 3784, -1567, -1567, 3784, -3784, 1567],
    [799, -2276, 3406, -4017, 4017, -3406, 2276, -799],
];

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    hold: u32,
    left: u32,
}
impl Bits<'_> {
    /// The next bit; a marker is not passed: from there on zeros are read, as most decoders do.
    fn bit(&mut self) -> u32 {
        if self.left == 0 {
            let b = self.data.get(self.at).copied().unwrap_or(0);
            if b == 0xff {
                if self.data.get(self.at + 1).copied() == Some(0) {
                    self.at += 2;
                    self.hold = 0xff;
                } else {
                    self.hold = 0;
                }
            } else {
                self.at += 1;
                self.hold = b as u32;
            }
            self.left = 8;
        }
        self.left -= 1;
        (self.hold >> self.left) & 1
    }
    /// JPEG's signed value of `n` bits.
    fn value(&mut self, n: u32) -> i32 {
        let v = (0..n).fold(0i32, |v, _| v << 1 | self.bit() as i32);
        if n > 0 && v < 1 << (n - 1) { v - (1 << n) + 1 } else { v }
    }
    fn restart(&mut self) {
        self.left = 0;
        while self.at + 1 < self.data.len() && !(self.data[self.at] == 0xff && (0xd0..=0xd7).contains(&self.data[self.at + 1])) {
            self.at += 1;
        }
        self.at += 2;
    }
}

/// One Huffman symbol with table `n` (DC0 DC1 AC0 AC1) of the block's memory; `None` for a code that is not in it.
fn symbol(t: &[u8], n: usize, bits: &mut Bits) -> Option<u8> {
    const SYMBOLS: [(usize, usize); 4] = [(448, 12), (460, 12), (472, 162), (634, 162)];
    let mut code = 0u32;
    for k in 0..16 {
        code = code << 1 | bits.bit();
        let first = u16::from_le_bytes([t[256 + n * 32 + 2 * k], t[257 + n * 32 + 2 * k]]) as u32;
        let shorter = t[384 + n * 16 + k] as usize;
        let upto = if k == 15 { SYMBOLS[n].1 } else { t[385 + n * 16 + k] as usize };
        if code >= first && ((code - first) as usize) < upto.saturating_sub(shorter) {
            return t.get(SYMBOLS[n].0 + shorter + (code - first) as usize).copied();
        }
    }
    None
}

fn idct(c: &[i32; 64], out: &mut [u8], pitch: usize) {
    let mut m = [0i32; 64];
    for v in 0..8 {
        for x in 0..8 {
            m[v * 8 + x] = ((0..8).map(|u| c[v * 8 + u] * BASIS[u][x]).sum::<i32>() + (1 << 9) >> 10).clamp(-0xffff, 0xffff);
        }
    }
    for x in 0..8 {
        for y in 0..8 {
            let s = (0..8).map(|v| m[v * 8 + x] * BASIS[v][y]).sum::<i32>();
            out[y * pitch + x] = (((s + (1 << 15)) >> 16) + 128).clamp(0, 255) as u8;
        }
    }
}

/// The three planes at full size, with the luma pitch (chroma half of it), or `None` if the data does not decode.
fn decode(t: &[u8], data: &[u8], first_bit: u32, w: usize, h: usize, rows: usize, select: u32, restart: usize) -> Option<([Vec<u8>; 3], usize)> {
    let (across, down) = (w.div_ceil(16), h.div_ceil(8 * rows));
    let pitch = across * 16;
    let mut planes = [alloc::vec![0u8; pitch * down * 8 * rows], alloc::vec![0u8; pitch / 2 * down * 8], alloc::vec![0u8; pitch / 2 * down * 8]];
    let mut bits = Bits { data, at: (first_bit / 8) as usize, hold: 0, left: 0 };
    let mut dc = [0i32; 3];
    for mcu in 0..across * down {
        if restart != 0 && mcu != 0 && mcu % restart == 0 {
            bits.restart();
            dc = [0; 3];
        }
        for component in 0..3 {
            let shift = 10 * component as u32;
            let quant = 64 * ((select >> (6 + shift)) & 1) as usize;
            let (dc_table, ac_table) = (((select >> (8 + shift)) & 1) as usize, 2 + ((select >> (9 + shift)) & 1) as usize);
            for block in 0..if component == 0 { 2 * rows } else { 1 } {
                let mut c = [0i32; 64];
                let n = symbol(t, dc_table, &mut bits)?;
                if n > 11 {
                    return None;
                }
                dc[component] += bits.value(n as u32);
                c[0] = dc[component] * t[quant] as i32;
                let mut k = 1;
                while k < 64 {
                    let s = symbol(t, ac_table, &mut bits)?;
                    if s == 0 {
                        break;
                    }
                    k += (s >> 4) as usize;
                    if s & 15 != 0 {
                        if k > 63 {
                            return None;
                        }
                        // 11-bit coefficients times 8-bit quantizers, kept where the sums of `idct` cannot overflow
                        c[ZIGZAG[k] as usize] = (bits.value((s & 15) as u32) * t[quant + k] as i32).clamp(-16384, 16383);
                    }
                    k += 1;
                }
                c[0] = c[0].clamp(-16384, 16383);
                let p = if component == 0 { pitch } else { pitch / 2 };
                let (mx, my) = (mcu % across, mcu / across);
                let (x, y) = if component == 0 { (mx * 16 + block % 2 * 8, my * 8 * rows + block / 2 * 8) } else { (mx * 8, my * 8) };
                idct(&c, &mut planes[component][y * p + x..], p);
            }
        }
    }
    Some((planes, pitch))
}

impl<H: Host> Emu<H> {
    /// A write to 0xc000 (stock mode): bit 6 going from 0 to 1 in decoder mode runs the job.
    pub(crate) fn jpeg_control(&mut self, v: u32) {
        let start = v & !self.sprv[0xc000] & 0x40 != 0 && v & 0x23 == 0x23;
        self.sprv[0xc000] = v;
        if start {
            let ok = self.jpeg_decode().is_some();
            self.sprv[0xc040] |= if ok { 0x40 } else { 0x20 };
        }
    }
    fn jpeg_decode(&mut self) -> Option<()> {
        let r = |a: u32| self.sprv[a as usize];
        let (w, h) = ((r(0xc00c) >> 16) as usize, (r(0xc00c) & 0xffff) as usize);
        let (ow, oh) = ((r(0xc078) >> 16) as usize, (r(0xc078) & 0xffff) as usize);
        let pitch = match (r(0xc0c0) & 0xfff) as usize { 0 => ow, p => p };
        let (data, first_bit, y_out, vu_out) = (r(0xc020), r(0xc02c), r(0xc010), r(0xc014));
        let (select, restart, rows) = (r(0xc04c), r(0xc034) as usize, if r(0xc000) & 0x1_0000 != 0 { 1 } else { 2 });
        if self.verbose > 0 {
            elog!(self, "JPEG decode: {}x{} 4:2:{} from {:08x} bit {} to {}x{} pitch {} at {:08x}/{:08x}", w, h, if rows == 2 { 0 } else { 2 }, data, first_bit, ow, oh, pitch, y_out, vu_out);
        }
        if w == 0 || h == 0 || ow == 0 || oh == 0 || w > 4096 || h > 4096 || ow > 4096 || oh > 4096 || pitch < ow {
            elog!(self, "JPEG decode: sizes not understood");
            return None;
        }
        // the block has no length: it is given everything up to the end of the RAM
        let decoded = {
            let tables = self.mem(TABLES, TABLES_BYTES)?;
            let stream = self.mem(data, crate::DDR_BASE.wrapping_add(crate::DDR_SIZE).checked_sub(data)?)?;
            decode(tables, stream, first_bit, w, h, rows, select, restart)
        };
        let Some(([luma, cb, cr], from)) = decoded else {
            elog!(self, "JPEG decode: the data does not decode");
            return None;
        };
        let out = self.mem_mut(y_out, (pitch * oh) as u32)?;
        for y in 0..oh {
            for x in 0..ow {
                out[y * pitch + x] = luma[y * h / oh * from + x * w / ow];
            }
        }
        let out = self.mem_mut(vu_out, (pitch * (oh / 2)) as u32)?;
        for y in 0..oh / 2 {
            for x in 0..ow / 2 {
                let i = (2 * y) * h / oh / rows * (from / 2) + (2 * x) * w / ow / 2;
                out[y * pitch + 2 * x] = cr[i];
                out[y * pitch + 2 * x + 1] = cb[i];
            }
        }
        Some(())
    }
}
