//! The JPEG peripheral at 0xc000..0xc148: a baseline decode or encode done in one go when the image starts it.
//!
//! What the registers mean comes from appotech-sdk's research/jpeg.md and src/jpeg.c (verified there on the Action Vision)
//! and from this camera's driver, which writes the same ones (re/stock-211646.dis 0x02031c80..0x02032570):
//!   c000 bit 6 starts the job, bit 16 selects 4:2:2 instead of 4:2:0; c00c source size (w << 16 | h); c010/c014 output Y and
//!   VU planes; c020 entropy-coded data (word address), c02c its first bit; c034 restart interval; c04c the tables of each
//!   component; c078 output size; c0c0 source width << 16 | output pitch; on-chip memory 0x66400: two quantizers in zigzag
//!   order, then for DC0 DC1 AC0 AC1 the first code of each length, the count of shorter codes, and the symbols.
//! Completion: c040 bit 6 and interrupt line 22 (handler 0x02032320), cleared through c0b0.
//! INVENTED: that the job takes no time, nearest-pixel scaling (the chip filters), a pitch field of 0 meaning the output width,
//! 0xc040 bit 5 for data that does not decode (the handler records bits 5, 8, 12 and 13 as errors), and that c004 (set only when
//! the output is a quarter of the source) changes nothing.
//!
//! Encoding (appotech-sdk's research/jpeg.md; stock 0x02032574..0x02032b24, the same writes): started by c000 bit 8 and then
//! c0a4 = 800; c078 size in RAM, c00c size of the file's picture, no smaller, c07c/c080 their ratios, c020/c024 NV21 planes (pitch: width in RAM rounded up to 32), c010 output, c014 its end (low 28 bits),
//! c01c the end of the file rounded up to eight bytes; on-chip memory 0x66000: two quantizers in zigzag order, +128 the code
//! counts of DC0 DC1 AC0 AC1, +192 +220 +248 +426 their symbols, and at 66c00 66c20 66800 66a00 the codes by symbol,
//! (length - 1) << 12 | low 12 bits. INVENTED: nearest-pixel enlarging (the chip filters), a failure when asked to reduce (the chip was seen to spoil blocks), the layout of the headers it writes (the real one is only known to make a
//! complete baseline 4:2:0 JFIF file), that it takes no time, c040 bit 7 for an output that does not fit, and that c004,
//! c030, c03c and the quality selector in c000 change nothing. The longer codes' upper bits are taken to be ones, as in
//! the standard's tables.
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

/// One Huffman symbol with table `n` (DC0 DC1 AC0 AC1) of the peripheral's memory; `None` for a code that is not in it.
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
    /// A write to 0xc000: bit 6 going from 0 to 1 in decoder mode runs the job.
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
        if select & 7 != 2 && self.log_once(82, select & 7) {
            elog!(self, "JPEG decode: the first component's horizontal sampling is given as {} (JPEG0_COM (c04c) bits 2:0), not 2: never tried on the camera, and decoded here as 2, so the picture is wrong for a 4:4:4 file", select & 7);
        }
        if [w, h, ow, oh].iter().any(|n| !(1..4096).contains(n)) || pitch < ow {
            elog!(self, "JPEG decode: sizes not understood (the camera's takes less than 4096)");
            return None;
        }
        // the peripheral has no length: it is given everything up to the end of the RAM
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

/// Entropy-coded bits, with the stuffing zero after each ff.
struct Out {
    data: Vec<u8>,
    hold: u32,
    held: u32,
}
impl Out {
    fn put(&mut self, code: u32, bits: u32) {
        for k in (0..bits).rev() {
            self.hold = self.hold << 1 | ((code >> k) & 1);
            self.held += 1;
            if self.held == 8 {
                self.data.push(self.hold as u8);
                if self.hold as u8 == 0xff {
                    self.data.push(0);
                }
                self.hold = 0;
                self.held = 0;
            }
        }
    }
    fn segment(&mut self, marker: u8, body: &[u8]) {
        self.data.extend_from_slice(&[0xff, marker]);
        self.data.extend_from_slice(&((body.len() + 2) as u16).to_be_bytes());
        self.data.extend_from_slice(body);
    }
}

/// The forward transform and quantization of one block, in zigzag order.
fn fdct(samples: &[u8; 64], quant: &[u8]) -> [i32; 64] {
    let mut m = [0i64; 64];
    for y in 0..8 {
        for u in 0..8 {
            m[y * 8 + u] = (0..8).map(|x| (samples[y * 8 + x] as i64 - 128) * BASIS[u][x] as i64).sum();
        }
    }
    core::array::from_fn(|k| {
        let (u, v) = (ZIGZAG[k] as usize % 8, ZIGZAG[k] as usize / 8);
        let value: i64 = (0..8).map(|y| m[y * 8 + u] * BASIS[v][y] as i64).sum();
        let divisor = (quant[k].max(1) as i64) << 26;
        ((value + value.signum() * divisor / 2) / divisor) as i32
    })
}

/// The code of each symbol, `(bits, length)`, of one of the packed tables.
fn codes(packed: &[u8]) -> Vec<(u32, u32)> {
    packed.chunks_exact(2).map(|p| {
        let v = u16::from_le_bytes([p[0], p[1]]) as u32;
        let length = (v >> 12) + 1;
        let low = v & 0xfff;
        (if length > 12 { low | ((1 << (length - 12)) - 1) << 12 } else { low }, length)
    }).collect()
}

impl<H: Host> Emu<H> {
    pub(crate) fn jpeg_encode(&mut self) {
        let status = if self.jpeg_encode_job().is_some() { 0x40 } else { 0x80 };
        self.sprv[0xc040] |= status;
    }
    fn jpeg_encode_job(&mut self) -> Option<()> {
        // (sw, sh) in RAM, (w, h) in the file
        let pair = |v: u32| ((v >> 16) as usize, (v & 0xffff) as usize);
        let ((sw, sh), (w, h)) = (pair(self.sprv[0xc078]), pair(self.sprv[0xc00c]));
        let (y_at, vu_at, out_at) = (self.sprv[0xc020], self.sprv[0xc024], self.sprv[0xc010]);
        let capacity = (self.sprv[0xc014] & 0x0fff_ffff).checked_sub(out_at & 0x0fff_ffff)?;
        if self.verbose > 0 {
            elog!(self, "JPEG encode: {}x{} as {}x{} from {:08x}/{:08x} to {:08x}, at most {} bytes", sw, sh, w, h, y_at, vu_at, out_at, capacity);
        }
        if sw < 2 || sh < 2 || w > 4095 || h > 4095 {
            elog!(self, "JPEG encode: size not understood (the camera's counts it modulo 4096)");
            return None;
        }
        if w < sw || h < sh {
            elog!(self, "JPEG encode: {}x{} to {}x{}: the encoder does not reduce, the camera's file is garbled", sw, sh, w, h);
            return None;
        }
        let (across, down) = (self.sprv[0xc07c], self.sprv[0xc080]);
        if (across, down) != (((sw << 16).div_ceil(w)) as u32, ((sh << 16).div_ceil(h)) as u32) {
            elog!(self, "JPEG encode: the ratios {:x} and {:x} are not those of the sizes, {}x{} to {}x{}; the sizes are used", across, down, sw, sh, w, h);
        }
        let pitch = sw.next_multiple_of(32);
        let t = self.mem(0x0006_6000, 0x1000)?.to_vec();
        self.dma_aligned("the JPEG encoder's plane of brightness", 0xc020, y_at, 32);
        self.dma_aligned("the JPEG encoder's plane of colour", 0xc024, vu_at, 32);
        self.dma_aligned("the JPEG encoder's output", 0xc010, out_at, 32);
        self.dma_reads("JPEG encoder", y_at, (pitch * sh) as u32);
        self.dma_reads("JPEG encoder", vu_at, (pitch * (sh / 2)) as u32);
        let luma = self.mem(y_at, (pitch * sh) as u32)?.to_vec();
        let vu = self.mem(vu_at, (pitch * (sh / 2)) as u32)?.to_vec();
        let mut out = Out { data: alloc::vec![0xff, 0xd8], hold: 0, held: 0 };
        out.segment(0xe0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
        for n in 0..2 {
            let mut body = alloc::vec![n as u8];
            body.extend_from_slice(&t[64 * n..64 * n + 64]);
            out.segment(0xdb, &body);
        }
        let mut frame = alloc::vec![8, (h >> 8) as u8, h as u8, (w >> 8) as u8, w as u8, 3];
        frame.extend_from_slice(&[1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
        out.segment(0xc0, &frame);
        for (n, (class, at, most)) in [(0x00u8, 192usize, 12usize), (0x01, 220, 12), (0x10, 248, 162), (0x11, 426, 162)].into_iter().enumerate() {
            let counts = &t[128 + 16 * n..144 + 16 * n];
            let total = counts.iter().map(|&c| c as usize).sum::<usize>().min(most);
            let mut body = alloc::vec![class];
            body.extend_from_slice(counts);
            body.extend_from_slice(&t[at..at + total]);
            out.segment(0xc4, &body);
        }
        out.segment(0xda, &[3, 1, 0x00, 2, 0x11, 3, 0x11, 0, 63, 0]);
        let tables = [codes(&t[0xc00..0xc20]), codes(&t[0xc20..0xc40]), codes(&t[0x800..0xa00]), codes(&t[0xa00..0xc00])];
        let mut dc = [0i32; 3];
        for my in 0..h.div_ceil(16) {
            for mx in 0..w.div_ceil(16) {
                for block in 0..6 {
                    let component = [0, 0, 0, 0, 1, 2][block];
                    let samples: [u8; 64] = core::array::from_fn(|i| {
                        let (x, y) = (i % 8, i / 8);
                        if component == 0 {
                            let (x, y) = (mx * 16 + block % 2 * 8 + x, my * 16 + block / 2 * 8 + y);
                            luma[y.min(h - 1) * sh / h * pitch + x.min(w - 1) * sw / w]
                        } else {
                            let (x, y) = (mx * 8 + x, my * 8 + y);
                            let (cw, ch) = (w / 2, h / 2);
                            let cr_first = y.min(ch - 1) * (sh / 2) / ch * pitch + 2 * (x.min(cw - 1) * (sw / 2) / cw);
                            vu[cr_first + if component == 1 { 1 } else { 0 }]
                        }
                    });
                    let table = if component == 0 { 0 } else { 1 };
                    let c = fdct(&samples, &t[64 * table..64 * table + 64]);
                    let magnitude = |v: i32| (32 - v.unsigned_abs().leading_zeros(), if v < 0 { v - 1 } else { v } as u32);
                    let (n, bits) = magnitude(c[0] - dc[component]);
                    dc[component] = c[0];
                    let (code, length) = tables[table][n as usize & 15];
                    out.put(code, length);
                    out.put(bits, n);
                    let mut run = 0;
                    for &v in &c[1..] {
                        if v == 0 {
                            run += 1;
                            continue;
                        }
                        while run > 15 {
                            let (code, length) = tables[2 + table][0xf0];
                            out.put(code, length);
                            run -= 16;
                        }
                        let (n, bits) = magnitude(v.clamp(-1023, 1023));
                        let (code, length) = tables[2 + table][(run << 4 | n) as usize & 255];
                        out.put(code, length);
                        out.put(bits, n);
                        run = 0;
                    }
                    if run > 0 {
                        let (code, length) = tables[2 + table][0];
                        out.put(code, length);
                    }
                }
            }
        }
        if out.held != 0 {
            let fill = 8 - out.held;
            out.put((1 << fill) - 1, fill);
        }
        out.data.extend_from_slice(&[0xff, 0xd9]);
        let n = out.data.len();
        let end = n.next_multiple_of(8);
        if end as u32 > capacity {
            elog!(self, "JPEG encode: {} bytes do not fit", n);
            return None;
        }
        self.mem_mut(out_at, end as u32)?[..n].copy_from_slice(&out.data);
        self.sprv[0xc01c] = out_at + end as u32;
        Some(())
    }
}
