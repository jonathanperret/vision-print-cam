//! The hardware JPEG decoder's job, done in software (stock mode only; see `Emu::stock_jpeg_start`).
//!
//! The block at SPRs 0xc000.. is described in appotech-sdk/research/jpeg.md and driven by the SDK's src/jpeg.c; this
//! file decodes what that driver (and the stock firmware's identical sequence, 0x02031d54..0x0203228c) hands the
//! hardware: a baseline Huffman stream in memory, with the quantisation and Huffman tables in the on-chip block at
//! 0x66400 (layout: jpeg.c `tables()`), 4:2:0 or 4:2:2, one scan, an optional restart interval. It is a plain baseline
//! decoder; the hardware's exact rounding is not known, so pixels differ from the real block's by the usual
//! few-percent IDCT differences. **Modelled from the SDK's reading of the registers, not measured here.**
use alloc::vec;
use alloc::vec::Vec;

/// cos(m pi / 16) for m = 0..=16.
const COS16: [f32; 17] = [
    1.0, 0.980_785_3, 0.923_879_5, 0.831_469_6, 0.707_106_8, 0.555_570_2, 0.382_683_43, 0.195_090_32, 0.0,
    -0.195_090_32, -0.382_683_43, -0.555_570_2, -0.707_106_8, -0.831_469_6, -0.923_879_5, -0.980_785_3, -1.0,
];

fn cosine(m: usize) -> f32 {
    let m = m % 32;
    if m <= 16 {
        COS16[m]
    } else {
        COS16[32 - m]
    }
}

const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35,
    42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// What the registers say about one decode.
pub struct Job<'a> {
    /// The stream from its first entropy byte (the hardware's word-aligned address plus its bit offset / 8).
    pub data: &'a [u8],
    /// Bit offset inside the first byte (0..7).
    pub bit: u32,
    pub width: usize,
    pub height: usize,
    /// 4:2:2 (two luma blocks per MCU) instead of 4:2:0 (four).
    pub s422: bool,
    pub restart: usize,
    /// The 796-byte table block (0x66400..): quantisers at 0 and 64, canonical codes and symbols after.
    pub tables: &'a [u8],
    /// Per component (Y, Cb, Cr): quantiser, DC table and AC table numbers (control register 0xc04c).
    pub select: [(usize, usize, usize); 3],
}

/// One decoded picture in the hardware's output format: the planes cover whole MCUs.
pub struct Picture {
    pub y: Vec<u8>,
    pub y_pitch: usize,
    /// Chroma planes at half width and (4:2:0) half height or (4:2:2) full height; Cb then Cr.
    pub cb: Vec<u8>,
    pub cr: Vec<u8>,
    pub c_pitch: usize,
    pub c_rows: usize,
}

struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
    bit: u32,
    cur: u32,
    left: u32,
}

impl<'a> Bits<'a> {
    fn byte(&mut self) -> u32 {
        // 0xff 0x00 is a stuffed 0xff; any other 0xff xx is a marker: zeros are supplied until it is skipped
        let b = *self.d.get(self.pos).unwrap_or(&0);
        if b == 0xff {
            let n = *self.d.get(self.pos + 1).unwrap_or(&0xd9);
            if n == 0 {
                self.pos += 2;
                return 0xff;
            }
            return 0;
        }
        self.pos += 1;
        b as u32
    }
    fn get(&mut self, n: u32) -> u32 {
        let mut v = 0;
        for _ in 0..n {
            if self.left == 0 {
                self.cur = self.byte();
                self.left = 8 - self.bit;
                self.bit = 0;
            }
            self.left -= 1;
            v = v << 1 | (self.cur >> self.left) & 1;
        }
        v
    }
    /// After a restart interval: drop the partial byte and the marker.
    fn restart(&mut self) {
        self.left = 0;
        while self.pos + 1 < self.d.len() && !(self.d[self.pos] == 0xff && (0xd0..=0xd7).contains(&self.d[self.pos + 1])) {
            if self.d[self.pos] == 0xff && self.d[self.pos + 1] != 0 {
                break;
            }
            self.pos += 1;
        }
        if self.pos + 1 < self.d.len() && self.d[self.pos] == 0xff && (0xd0..=0xd7).contains(&self.d[self.pos + 1]) {
            self.pos += 2;
        }
    }
}

/// Canonical Huffman table as the 0x66400 block holds it.
struct Huff<'a> {
    first: [u32; 16],
    cum: [u32; 16],
    symbols: &'a [u8],
}

fn huff<'a>(t: &'a [u8], j: usize) -> Huff<'a> {
    let mut h = Huff { first: [0; 16], cum: [0; 16], symbols: &[] };
    for k in 0..16 {
        let o = 256 + j * 32 + k * 2;
        h.first[k] = t[o] as u32 | (t[o + 1] as u32) << 8;
        h.cum[k] = t[384 + j * 16 + k] as u32;
    }
    let off = [448usize, 460, 472, 634][j];
    h.symbols = &t[off..];
    h
}

fn decode_symbol(b: &mut Bits, h: &Huff) -> u32 {
    let mut code = 0u32;
    for len in 0..16 {
        code = code << 1 | b.get(1);
        // codes of this length run from first[len] for as many symbols as the next length's first index minus this one's
        let count = if len < 15 { h.cum[len + 1].wrapping_sub(h.cum[len]) } else { 0xffff };
        if code >= h.first[len] && code - h.first[len] < count {
            let i = (h.cum[len] + code - h.first[len]) as usize;
            return *h.symbols.get(i).unwrap_or(&0) as u32;
        }
    }
    0
}

fn extend(v: u32, n: u32) -> i32 {
    if n == 0 {
        0
    } else if v < 1 << (n - 1) {
        v as i32 - (1 << n) + 1
    } else {
        v as i32
    }
}

fn block(b: &mut Bits, dc: &Huff, ac: &Huff, q: &[u8], pred: &mut i32) -> [f32; 64] {
    let mut coef = [0i32; 64];
    let n = decode_symbol(b, dc);
    let diff = extend(b.get(n.min(16)), n.min(16));
    *pred += diff;
    coef[0] = *pred * q[0] as i32;
    let mut k = 1;
    while k < 64 {
        let rs = decode_symbol(b, ac);
        let (r, s) = (rs >> 4, rs & 15);
        if s == 0 {
            if r == 15 {
                k += 16;
                continue;
            }
            break;
        }
        k += r as usize;
        if k > 63 {
            break;
        }
        let v = extend(b.get(s), s);
        coef[ZIGZAG[k] as usize] = v * q[k] as i32;
        k += 1;
    }
    // separable inverse DCT, f32; +128 level shift left to the caller
    let mut tmp = [0f32; 64];
    for x in 0..8 {
        for v in 0..8 {
            let mut s = 0.0;
            for u in 0..8 {
                if coef[v * 8 + u] != 0 {
                    let cu = if u == 0 { 0.353_553_4 } else { 0.5 };
                    s += cu * cosine((2 * x + 1) * u) * coef[v * 8 + u] as f32;
                }
            }
            tmp[v * 8 + x] = s;
        }
    }
    let mut out = [0f32; 64];
    for y in 0..8 {
        for x in 0..8 {
            let mut s = 0.0;
            for v in 0..8 {
                let cv = if v == 0 { 0.353_553_4 } else { 0.5 };
                s += cv * cosine((2 * y + 1) * v) * tmp[v * 8 + x];
            }
            out[y * 8 + x] = s;
        }
    }
    out
}

pub fn decode(job: &Job) -> Option<Picture> {
    if job.width == 0 || job.height == 0 || job.width > 2048 || job.height > 1536 || job.tables.len() < 796 {
        return None;
    }
    let (mw, mh) = (if true { 16 } else { 8 }, if job.s422 { 8 } else { 16 });
    let (mcux, mcuy) = ((job.width + mw - 1) / mw, (job.height + mh - 1) / mh);
    let y_pitch = mcux * 16;
    let c_pitch = mcux * 8;
    let c_rows = mcuy * if job.s422 { 8 } else { 8 };
    let mut pic = Picture { y: vec![0; y_pitch * mcuy * mh], y_pitch, cb: vec![128; c_pitch * c_rows], cr: vec![128; c_pitch * c_rows], c_pitch, c_rows };
    let t = job.tables;
    let dc: Vec<Huff> = (0..2).map(|j| huff(t, j)).collect();
    let ac: Vec<Huff> = (2..4).map(|j| huff(t, j)).collect();
    let mut bits = Bits { d: job.data, pos: 0, bit: job.bit & 7, cur: 0, left: 0 };
    let mut pred = [0i32; 3];
    let clamp = |v: f32| (v + 128.5).clamp(0.0, 255.0) as u8;
    let mut count = 0usize;
    for my in 0..mcuy {
        for mx in 0..mcux {
            if job.restart != 0 && count != 0 && count % job.restart == 0 {
                bits.restart();
                pred = [0; 3];
            }
            count += 1;
            let ny = if job.s422 { 2 } else { 4 };
            for i in 0..ny {
                let (sq, sd, sa) = job.select[0];
                let px = block(&mut bits, &dc[sd & 1], &ac[sa & 1], &t[sq * 64..sq * 64 + 64], &mut pred[0]);
                let (bx, by) = ((i & 1) * 8, (i >> 1) * 8);
                for y in 0..8 {
                    for x in 0..8 {
                        pic.y[(my * mh + by + y) * y_pitch + mx * 16 + bx + x] = clamp(px[y * 8 + x]);
                    }
                }
            }
            for comp in 1..3 {
                let (sq, sd, sa) = job.select[comp];
                let px = block(&mut bits, &dc[sd & 1], &ac[sa & 1], &t[sq * 64..sq * 64 + 64], &mut pred[comp]);
                let plane = if comp == 1 { &mut pic.cb } else { &mut pic.cr };
                for y in 0..8 {
                    for x in 0..8 {
                        plane[(my * 8 + y) * c_pitch + mx * 8 + x] = clamp(px[y * 8 + x]);
                    }
                }
            }
        }
    }
    Some(pic)
}
