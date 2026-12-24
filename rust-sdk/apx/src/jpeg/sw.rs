//! A baseline decoder in software, for what the hardware does not take: it reads the file as it goes and writes one row of blocks
//! at a time, at full size, 1/2, 1/4 or 1/8 (from that many of each block's frequencies).
use super::{IN_BYTES, JpegError, Source, blit, parse::{Header, Huffman}};
use alloc::boxed::Box;

pub(super) const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43,
    36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

const FAST: u32 = 9;

/// A Huffman table ready to read with: codes of up to [`FAST`] bits by look-up, longer ones by length.
struct Table {
    /// `length << 8 | symbol`; 0: longer.
    fast: [u16; 1 << FAST],
    /// For each length, one past its last code, at 16 bits.
    limit: [u32; 17],
    delta: [i32; 17],
    symbols: [u8; 256],
}

impl Table {
    fn build(&mut self, h: &Huffman) {
        self.fast.fill(0);
        self.symbols = h.symbols;
        let (mut code, mut index) = (0u32, 0u32);
        for length in 1..=16u32 {
            let count = h.counts[length as usize - 1] as u32;
            self.delta[length as usize] = index as i32 - code as i32;
            if length <= FAST {
                for i in 0..count {
                    let first = ((code + i) << (FAST - length)) as usize;
                    let v = (length << 8) as u16 | h.symbols[(index + i) as usize & 255] as u16;
                    if let Some(slot) = self.fast.get_mut(first..first + (1 << (FAST - length))) {
                        slot.fill(v);
                    }
                }
            }
            code += count;
            index += count;
            self.limit[length as usize] = code << (16 - length);
            code <<= 1;
        }
    }
}

/// The coded bits of the file, read in pieces.
struct Bits<'a> {
    source: &'a mut dyn Source,
    pos: u64,
    end: u64,
    buf: &'a mut [u8],
    at: usize,
    have: usize,
    hold: u32,
    left: u32,
    /// A marker met: zeros from there on.
    marker: u8,
    /// Zero bytes made up after the data's end.
    made_up: u32,
}

impl Bits<'_> {
    fn byte(&mut self) -> Result<Option<u8>, JpegError> {
        if self.at == self.have {
            let n = (self.end.saturating_sub(self.pos)).min(self.buf.len() as u64) as usize;
            if n == 0 {
                return Ok(None);
            }
            self.have = self.source.read_at(self.pos, &mut self.buf[..n])?;
            self.pos += self.have as u64;
            self.at = 0;
            if self.have == 0 {
                return Ok(None);
            }
            crate::service();
        }
        self.at += 1;
        Ok(Some(self.buf[self.at - 1]))
    }
    /// At least 25 bits in `hold`, from the top.
    fn fill(&mut self) -> Result<(), JpegError> {
        while self.left <= 24 {
            let mut b = 0;
            if self.marker == 0 {
                match self.byte()? {
                    Some(0xff) => {
                        let mut next = self.byte()?;
                        while next == Some(0xff) {
                            next = self.byte()?;
                        }
                        match next {
                            Some(0) => b = 0xff,
                            Some(m) => self.marker = m,
                            None => self.marker = 0xd9,
                        }
                    }
                    Some(x) => b = x,
                    None => self.marker = 0xd9,
                }
            }
            if self.marker != 0 {
                self.made_up += 1;
                if self.made_up > 64 {
                    return Err(JpegError::Damaged);
                }
            }
            self.hold |= (b as u32) << (24 - self.left);
            self.left += 8;
        }
        Ok(())
    }
    #[inline(always)]
    fn drop(&mut self, n: u32) {
        self.hold <<= n;
        self.left -= n;
    }
    #[inline]
    fn symbol(&mut self, t: &Table) -> Result<u8, JpegError> {
        self.fill()?;
        let v = t.fast[(self.hold >> (32 - FAST)) as usize];
        if v != 0 {
            self.drop((v >> 8) as u32);
            return Ok(v as u8);
        }
        let top = self.hold >> 16;
        for length in FAST + 1..=16 {
            if top < t.limit[length as usize] {
                let i = (top >> (16 - length)) as i32 + t.delta[length as usize];
                self.drop(length);
                return Ok(t.symbols[i as usize & 255]);
            }
        }
        Err(JpegError::Damaged)
    }
    /// JPEG's signed value of `n` bits (1..=16).
    #[inline]
    fn value(&mut self, n: u32) -> Result<i32, JpegError> {
        self.fill()?;
        let v = (self.hold >> (32 - n)) as i32;
        self.drop(n);
        Ok(if v < 1 << (n - 1) { v - (1 << n) + 1 } else { v })
    }
    fn restart(&mut self) -> Result<(), JpegError> {
        (self.hold, self.left) = (0, 0);
        // the marker has usually been met already; else it is next
        for _ in 0..64 {
            if (0xd0..=0xd7).contains(&self.marker) {
                (self.marker, self.made_up) = (0, 0);
                return Ok(());
            }
            if self.marker != 0 {
                break;
            }
            match self.byte()? {
                Some(0xff) => match self.byte()? {
                    Some(0) => {}
                    Some(m) => self.marker = m,
                    None => break,
                },
                Some(_) => {}
                None => break,
            }
        }
        Err(JpegError::Damaged)
    }
}

fn pixel(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

/// One 8 x 8 inverse transform (the usual integer one, 13-bit constants): columns, then rows.
fn idct8(c: &[i32; 64], out: &mut [u8], pitch: usize) {
    #[inline(always)]
    fn odd_even(x: [i32; 8]) -> ([i32; 4], [i32; 4]) {
        let z1 = (x[2] + x[6]) * 4433;
        let t2 = z1 - x[6] * 15137;
        let t3 = z1 + x[2] * 6270;
        let t0 = (x[0] + x[4]) << 13;
        let t1 = (x[0] - x[4]) << 13;
        let even = [t0 + t3, t1 + t2, t1 - t2, t0 - t3];
        let (a, b, c, d) = (x[7], x[5], x[3], x[1]);
        let (z1, z2, z3, z4) = (a + d, b + c, a + c, b + d);
        let z5 = (z3 + z4) * 9633;
        let (z1, z2, z3, z4) = (-z1 * 7373, -z2 * 20995, -z3 * 16069 + z5, -z4 * 3196 + z5);
        let odd = [d * 12299 + z1 + z4, c * 25172 + z2 + z3, b * 16819 + z2 + z4, a * 2446 + z1 + z3];
        (even, odd)
    }
    let mut m = [0i32; 64];
    for x in 0..8 {
        let col: [i32; 8] = core::array::from_fn(|y| c[8 * y + x]);
        if col[1..].iter().all(|&v| v == 0) {
            for y in 0..8 {
                m[8 * y + x] = col[0] << 2;
            }
            continue;
        }
        let (e, o) = odd_even(col);
        for k in 0..4 {
            m[8 * k + x] = (e[k] + o[k] + (1 << 10)) >> 11;
            m[8 * (7 - k) + x] = (e[k] - o[k] + (1 << 10)) >> 11;
        }
    }
    for y in 0..8 {
        let row: [i32; 8] = core::array::from_fn(|x| m[8 * y + x]);
        let (e, o) = odd_even(row);
        let line = &mut out[y * pitch..][..8];
        for k in 0..4 {
            const HALF: i32 = (1 << 17) + (128 << 18);
            line[k] = pixel((e[k] + o[k] + HALF) >> 18);
            line[7 - k] = pixel((e[k] - o[k] + HALF) >> 18);
        }
    }
}

/// `n` x `n` pixels (4 or 2) from the lowest `n` x `n` frequencies.
fn idct_small(c: &[i32; 64], n: usize, out: &mut [u8], pitch: usize) {
    // C(u) / 2 * cos((2 x + 1) u pi / 2 n), times 4096: rows x.
    const FOUR: [[i32; 4]; 4] = [[1448, 1892, 1448, 784], [1448, 784, -1448, -1892], [1448, -784, -1448, 1892], [1448, -1892, 1448, -784]];
    const TWO: [[i32; 4]; 4] = [[1448, 1448, 0, 0], [1448, -1448, 0, 0], [0; 4], [0; 4]];
    let b = if n == 4 { &FOUR } else { &TWO };
    let mut m = [[0i32; 4]; 4];
    for v in 0..n {
        for x in 0..n {
            m[v][x] = ((0..n).map(|u| c[8 * v + u] * b[x][u]).sum::<i32>() + (1 << 9)) >> 10;
        }
    }
    for y in 0..n {
        for x in 0..n {
            let s = (0..n).map(|v| m[v][x] * b[y][v]).sum::<i32>();
            out[y * pitch + x] = pixel((s + (1 << 13) + (128 << 14)) >> 14);
        }
    }
}

/// Decodes the file at `base`, `len` bytes long, which `h` describes, into `dest` as `plan` says.
#[allow(clippy::too_many_arguments)]
pub(super) fn decode(h: &Header, source: &mut dyn Source, base: u64, len: u64, window: &mut [u8; IN_BYTES], work: &mut [u8], plan: &blit::Plan, dest: &mut blit::Dest<'_>) -> Result<(), JpegError> {
    let (width, height) = (h.width as usize, h.height as usize);
    // The smallest of 8, 4, 2, 1 pixels a block that still fills the target.
    let n = [1usize, 2, 4, 8].into_iter().find(|n| (width * n).div_ceil(8) >= plan.across && (height * n).div_ceil(8) >= plan.down).unwrap_or(8);
    let color = h.count == 3;
    let (hmax, vmax) = (h.comp[0].h as usize, h.comp[0].v as usize);
    let (ch, cv) = if color { (h.comp[1].h as usize, h.comp[1].v as usize) } else { (1, 1) };
    let mcus = (width.div_ceil(8 * hmax), height.div_ceil(8 * vmax));
    let (dw, dh) = ((width * n).div_ceil(8), (height * n).div_ceil(8));
    let (pitch, rows) = (mcus.0 * hmax * n, vmax * n);
    let (cpitch, crows) = if color { (mcus.0 * ch * n, cv * n) } else { (pitch, rows) };
    let need = pitch * rows + 2 * cpitch * crows;
    if need > work.len() || mcus.0 * mcus.1 > 1 << 20 {
        return Err(JpegError::TooBig);
    }
    let (luma, rest) = work.split_at_mut(pitch * rows);
    let (cb, rest) = rest.split_at_mut(cpitch * crows);
    let cr = &mut rest[..cpitch * crows];
    cb.fill(128);
    cr.fill(128);

    // SAFETY: a Table is integers, for which zeros are a value.
    let mut tables: Box<[Table; 6]> = unsafe { Box::<[Table; 6]>::new_zeroed().assume_init() };
    for i in 0..h.count {
        tables[2 * i].build(&h.dc[h.comp[i].dc as usize]);
        tables[2 * i + 1].build(&h.ac[h.comp[i].ac as usize]);
    }
    // Quantizers by natural position.
    let quant: [[i32; 64]; 3] = core::array::from_fn(|i| {
        let mut q = [0; 64];
        for (k, &z) in ZIGZAG.iter().enumerate() {
            q[z as usize] = h.quant[h.comp[i.min(h.count - 1)].q as usize][k] as i32;
        }
        q
    });

    let mut bits = Bits { source, pos: base + h.data.min(len), end: base + len, buf: &mut window[..], at: 0, have: 0, hold: 0, left: 0, marker: 0, made_up: 0 };
    let mut dc = [0i32; 3];
    let mut done = 0u32;
    for my in 0..mcus.1 {
        for mx in 0..mcus.0 {
            if h.restart != 0 && done == h.restart {
                bits.restart()?;
                dc = [0; 3];
                done = 0;
            }
            done += 1;
            for i in 0..h.count {
                let c = &h.comp[i];
                let (bh, bv) = if color { (c.h as usize, c.v as usize) } else { (1, 1) };
                for block in 0..bh * bv {
                    let mut f = [0i32; 64];
                    let size = bits.symbol(&tables[2 * i])? as u32;
                    if size > 15 {
                        return Err(JpegError::Damaged);
                    }
                    if size != 0 {
                        dc[i] = dc[i].wrapping_add(bits.value(size)?).clamp(-32768, 32767);
                    }
                    f[0] = (dc[i] * quant[i][0]).clamp(-32768, 32767);
                    let mut k = 1;
                    while k < 64 {
                        let s = bits.symbol(&tables[2 * i + 1])?;
                        let (run, size) = ((s >> 4) as usize, (s & 15) as u32);
                        if size == 0 {
                            if run != 15 {
                                break;
                            }
                            k += 16;
                            continue;
                        }
                        k += run;
                        if k > 63 {
                            return Err(JpegError::Damaged);
                        }
                        let v = bits.value(size)?;
                        let z = ZIGZAG[k] as usize;
                        if z % 8 < n && z / 8 < n {
                            f[z] = v.saturating_mul(quant[i][z]).clamp(-32768, 32767);
                        }
                        k += 1;
                    }
                    let (plane, p, bw) = match i {
                        0 => (&mut *luma, pitch, bh),
                        1 => (&mut *cb, cpitch, bh),
                        _ => (&mut *cr, cpitch, bh),
                    };
                    let (x, y) = ((mx * bw + block % bw) * n, (block / bw) * n);
                    let out = &mut plane[y * p + x..];
                    match n {
                        8 => idct8(&f, out, p),
                        1 => out[0] = pixel(((f[0] + 4) >> 3) + 128),
                        _ => idct_small(&f, n, out, p),
                    }
                }
            }
        }
        crate::service();
        let v0 = my * rows;
        if v0 < dh {
            let strip = blit::Strip {
                luma,
                pitch,
                cb,
                cr,
                cpitch,
                step: 1,
                hshift: if color { (hmax / ch).trailing_zeros() } else { 0 },
                vshift: if color { (vmax / cv).trailing_zeros() } else { 0 },
                v0,
                rows: rows.min(dh - v0),
            };
            plan.draw(dest, &strip, (dw, dh));
        }
    }
    Ok(())
}
