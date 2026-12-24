//! The JPEG block at 0xc000..0xc148, decoding and encoding, polled. The registers and their values are those of the SDK's
//! `jpeg.c` (verified on a sister board); this camera's firmware writes the same ones (decoder 0x02031c80..0x02032570; encoder
//! 0x02032574..0x02032b24, called by its photo encode task 0x02049b14 and 0x0203f0c4; tables copied to 0x66000 by 0x0202c87c).
//! Interrupt 22 stays masked. No pin is involved.
use super::{JpegError, WORK_BYTES, blit::Strip, parse::Header};
use crate::spr::{clear, read, set, write};
use crate::{sys, time::Instant, time::TICK_HZ};

const JD: u32 = 0xc000;
/// Scaler coefficients, the same for both directions.
const FILTER: [u32; 40] = [
    0x40000000, 0x3ffa02ff, 0x39f604ff, 0x32f504ff, 0x28f504ff, 0x1df703ff, 0x12fa0200, 0x08fd0100, 0, 0x0001fd08, 0x0002fa12,
    0xff03f71d, 0xff04f528, 0xff04f532, 0xff04f639, 0xff023ffa, 0x00004000, 0x00063dfd, 0xfe0f37fc, 0xfd192ffb, 0xfc2424fc,
    0xfb2f19fd, 0xfc370ffe, 0xfd3d0600, 0x40000000, 0x3ffa02ff, 0x39f604ff, 0x32f504ff, 0x28f504ff, 0x1df703ff, 0x12fa0200,
    0x08fd0100, 0, 0x0001fd08, 0x0002fa12, 0xff03f71d, 0xff04f528, 0xff04f532, 0xff04f639, 0xff023ffa,
];
const ZIGZAG: [u8; 64] = crate::jpeg::sw::ZIGZAG;

fn delay_ms(ms: u32) {
    unsafe { sys::apx_delay_ms(ms) }
}

#[inline(never)]
fn start_engine() {
    clear(0x4800, 1 << 16 | 1 << 22);
    clear(0x8840, 1 << 31);
    clear(0x8880, 4);
    delay_ms(1);
    set(0x8880, 4);
    delay_ms(1);
    write(JD, 0);
    write(0xb800, 0);
    // One by one, not in a loop: every write's register is then a constant in the listing, which check_disasm.py asks for. The
    // first eight coefficients go to 0xc084, the others to 0xc0c4.
    macro_rules! filter {
        ($base:expr; $($n:literal)*) => { $(write(JD + $base + 4 * $n, FILTER[$n]);)* };
    }
    filter!(0x84; 0 1 2 3 4 5 6 7);
    filter!(0xa4; 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32 33 34 35 36 37 38 39);
    write(JD + 0x148, 0x22105105);
    write(JD + 0xb0, 4092);
}

#[inline(never)]
fn stop_engine() {
    set(JD, 128);
    write(JD, 0);
    write(JD + 0xb0, 4092);
    write(JD + 0x10, 0);
    write(JD + 0x14, 0);
    write(JD + 0x20, 0);
    write(JD + 0x24, 0);
    write(0xb800, 0);
}

/// Waits for the job; at most two seconds.
fn finish(encoding: bool) -> Result<(), JpegError> {
    let from = Instant::now();
    loop {
        let status = read(JD + 0x40);
        if status & 0x3120 != 0 || (encoding && status & 0x89 != 0 && status & 0x40 == 0) {
            crate::println!("apx: jpeg: engine status {status:#x}");
            return Err(JpegError::Hardware);
        }
        if status & 0x40 != 0 {
            return Ok(());
        }
        if from.ticks_since() > 2 * TICK_HZ {
            crate::println!("apx: jpeg: engine status {status:#x}, no end");
            return Err(JpegError::Hardware);
        }
        unsafe { sys::apx_maintenance() };
    }
}

fn sram8(at: u32, v: u8) {
    // SAFETY: the JPEG block's table memory, on the chip.
    unsafe { core::ptr::write_volatile(at as *mut u8, v) }
}
fn sram16(at: u32, v: u16) {
    // SAFETY: as above, at an even address.
    unsafe { core::ptr::write_volatile(at as *mut u16, v) }
}

/// A decoded picture: NV21 in the work buffer.
pub(crate) struct HwImage<'a> {
    planes: &'a [u8],
    width: usize,
    height: usize,
    pitch: usize,
}

impl HwImage<'_> {
    pub(super) fn size(&self) -> (usize, usize) {
        (self.width, self.height)
    }
    pub(super) fn strip(&self) -> Strip<'_> {
        let (luma, vu) = self.planes.split_at(self.pitch * self.height);
        Strip { luma, pitch: self.pitch, cr: vu, cb: &vu[1..], cpitch: self.pitch, step: 2, hshift: 1, vshift: 1, v0: 0, rows: self.height }
    }
}

/// Decodes `input[..len]`, which `h` describes, to `width` x `height` (no larger than the source).
#[inline(never)]
pub(super) fn decode<'a>(h: &Header, input: &mut [u8], len: usize, work: &'a mut [u8], size: (usize, usize)) -> Result<HwImage<'a>, JpegError> {
    let (width, height) = size;
    let pitch = width.next_multiple_of(32);
    let bytes = pitch * height * 3 / 2;
    let data = h.data as usize;
    if bytes > WORK_BYTES || len + 64 > input.len() || data >= len || width < 2 || height < 2 || width > h.width as usize || height > h.height as usize {
        return Err(JpegError::TooBig);
    }
    // The block is given no length: the data must end in an EOI, with nothing but restart markers before it.
    let mut at = data;
    loop {
        match input[at..len].iter().position(|&b| b == 0xff) {
            None => return Err(JpegError::Damaged),
            Some(n) => at += n + 1,
        }
        while at < len && input[at] == 0xff {
            at += 1;
        }
        match if at < len { input[at] } else { 0xff } {
            0 => {}
            0xd0..=0xd7 if h.restart != 0 => {}
            0xd9 => break,
            _ => return Err(JpegError::Damaged),
        }
    }
    input[len..len + 64].fill(0);

    start_engine();
    // The block has two quantizers.
    let tables: [usize; 3] = core::array::from_fn(|i| h.comp[i].q as usize);
    let first = tables[0];
    let second = tables[1..].iter().copied().find(|&t| h.quant[t] != h.quant[first]).unwrap_or(first);
    let quant = |i: usize| (h.quant[tables[i]] != h.quant[first]) as u32;
    let t = 0x66400;
    for j in 0..796 {
        sram8(t + j, 0);
    }
    for k in 0..64 {
        sram8(t + k, h.quant[first][k as usize] as u8);
        sram8(t + 64 + k, h.quant[second][k as usize] as u8);
    }
    let huff = [&h.dc[0], &h.dc[1], &h.ac[0], &h.ac[1]];
    for (j, table) in (0u32..).zip(huff) {
        let (mut code, mut total) = (0u32, 0u32);
        for k in 0..16 {
            sram8(t + 256 + j * 32 + 2 * k, code as u8);
            sram8(t + 256 + j * 32 + 2 * k + 1, (code >> 8) as u8);
            sram8(t + 384 + j * 16 + k, total as u8);
            let count = table.counts[k as usize] as u32;
            total += count;
            code = (code + count) * 2;
        }
        let symbols = [448, 460, 472, 634][j as usize];
        let most = if j < 2 { 12 } else { 162 };
        for k in 0..total.min(most) {
            sram8(t + symbols + k, table.symbols[k as usize]);
        }
    }

    let from = input.as_ptr() as u32 + data as u32;
    let out = work.as_mut_ptr();
    unsafe {
        sys::apx_dma_clean(input.as_ptr().cast(), (len + 64).next_multiple_of(32));
        sys::apx_dma_invalidate(out.cast(), bytes.next_multiple_of(32));
    }
    write(JD, 0x60000023 | if h.comp[0].v == 1 { 0x10000 } else { 0 });
    write(JD + 4, 0);
    write(JD + 0xc, h.width << 16 | h.height);
    write(JD + 0x10, out as u32);
    write(JD + 0x14, out as u32 + (pitch * height) as u32);
    write(JD + 0x20, from & !3);
    write(JD + 0x24, 0);
    write(JD + 0x2c, (from & 3) * 8);
    write(JD + 0x28, 0);
    write(JD + 0x34, h.restart);
    write(JD + 0x3c, 0x80000160);
    let mut control = 0x902402 | (h.comp[0].v as u32) << 3;
    const SHIFTS: [[u32; 3]; 3] = [[6, 8, 9], [16, 18, 19], [26, 28, 29]];
    for (i, s) in SHIFTS.iter().enumerate() {
        control |= quant(i) << s[0] | (h.comp[i].dc as u32) << s[1] | (h.comp[i].ac as u32) << s[2];
    }
    write(JD + 0x4c, control);
    write(JD + 0x78, (width as u32) << 16 | height as u32);
    write(JD + 0x7c, horizontal_ratio(h.width, width as u32));
    write(JD + 0x80, ((h.height << 16) + height as u32 - 1) / height as u32);
    write(JD + 0xc0, h.width << 16 | pitch as u32);
    set(JD, 0x20000063);
    let done = finish(false);
    stop_engine();
    unsafe { sys::apx_dma_invalidate(out.cast(), bytes.next_multiple_of(32)) };
    done?;
    Ok(HwImage { planes: &work[..bytes], width, height, pitch })
}

fn horizontal_ratio(source: u32, target: u32) -> u32 {
    let mut exponent = 0;
    let mut reduced = source;
    while reduced > 1920 {
        exponent += 1;
        reduced = (source + (1 << exponent) - 1) >> exponent;
    }
    let mut chunks = reduced / (target * 4);
    while chunks != 0 {
        exponent += 1;
        chunks >>= 1;
    }
    reduced = (source + (1 << exponent) - 1) >> exponent;
    exponent << 18 | ((reduced << 16) + target - 1) / target
}

/// The standard tables (Annex K of the standard), luminance then chrominance, rows first.
const QUANT: [[u8; 64]; 2] = [
    [
        16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29, 51, 87, 80, 62,
        18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
    ],
    [
        17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99, 47, 66, 99, 99, 99, 99, 99, 99,
        99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    ],
];
/// Codes of each length for DC luminance, DC chrominance, AC luminance, AC chrominance.
const COUNTS: [[u8; 16]; 4] = [
    [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0],
    [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0],
    [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 125],
    [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 119],
];
const DC_SYMBOLS: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
const AC_LUMA: [u8; 162] = [
    1, 2, 3, 0, 4, 17, 5, 18, 33, 49, 65, 6, 19, 81, 97, 7, 34, 113, 20, 50, 129, 145, 161, 8, 35, 66, 177, 193, 21, 82, 209, 240,
    36, 51, 98, 114, 130, 9, 10, 22, 23, 24, 25, 26, 37, 38, 39, 40, 41, 42, 52, 53, 54, 55, 56, 57, 58, 67, 68, 69, 70, 71, 72,
    73, 74, 83, 84, 85, 86, 87, 88, 89, 90, 99, 100, 101, 102, 103, 104, 105, 106, 115, 116, 117, 118, 119, 120, 121, 122, 131,
    132, 133, 134, 135, 136, 137, 138, 146, 147, 148, 149, 150, 151, 152, 153, 154, 162, 163, 164, 165, 166, 167, 168, 169, 170,
    178, 179, 180, 181, 182, 183, 184, 185, 186, 194, 195, 196, 197, 198, 199, 200, 201, 202, 210, 211, 212, 213, 214, 215, 216,
    217, 218, 225, 226, 227, 228, 229, 230, 231, 232, 233, 234, 241, 242, 243, 244, 245, 246, 247, 248, 249, 250,
];
const AC_CHROMA: [u8; 162] = [
    0, 1, 2, 3, 17, 4, 5, 33, 49, 6, 18, 65, 81, 7, 97, 113, 19, 34, 50, 129, 8, 20, 66, 145, 161, 177, 193, 9, 35, 51, 82, 240,
    21, 98, 114, 209, 10, 22, 36, 52, 225, 37, 241, 23, 24, 25, 26, 38, 39, 40, 41, 42, 53, 54, 55, 56, 57, 58, 67, 68, 69, 70,
    71, 72, 73, 74, 83, 84, 85, 86, 87, 88, 89, 90, 99, 100, 101, 102, 103, 104, 105, 106, 115, 116, 117, 118, 119, 120, 121,
    122, 130, 131, 132, 133, 134, 135, 136, 137, 138, 146, 147, 148, 149, 150, 151, 152, 153, 154, 162, 163, 164, 165, 166, 167,
    168, 169, 170, 178, 179, 180, 181, 182, 183, 184, 185, 186, 194, 195, 196, 197, 198, 199, 200, 201, 202, 210, 211, 212, 213,
    214, 215, 216, 217, 218, 226, 227, 228, 229, 230, 231, 232, 233, 234, 242, 243, 244, 245, 246, 247, 248, 249, 250,
];

/// The encoder's tables at 0x66000: quantizers in zigzag order, then the Huffman tables as counts, symbols, and codes looked up
/// by symbol (`(length - 1) << 12 | code`, the code's low 12 bits).
fn encoder_tables(quality: u8) {
    let q = quality.clamp(1, 100) as u32;
    let scale = if q < 50 { 5000 / q } else { 200 - 2 * q };
    let t = 0x66000;
    for j in 0..1024 {
        sram8(t + j, 0);
    }
    for (n, table) in (0u32..).zip(&QUANT) {
        for k in 0..64 {
            let v = (table[ZIGZAG[k as usize] as usize] as u32 * scale + 50) / 100;
            sram8(t + 64 * n + k, v.clamp(1, 255) as u8);
        }
    }
    let symbols: [&[u8]; 4] = [&DC_SYMBOLS, &DC_SYMBOLS, &AC_LUMA, &AC_CHROMA];
    let offsets = [192, 220, 248, 426];
    let packed = [0x66c00, 0x66c20, 0x66800, 0x66a00];
    for n in 0..4 {
        for (k, &c) in (0u32..).zip(&COUNTS[n]) {
            sram8(t + 128 + 16 * n as u32 + k, c);
        }
        for i in 0..if n < 2 { 16 } else { 256 } {
            sram16(packed[n] + 2 * i, 0);
        }
        let (mut code, mut index) = (0u32, 0usize);
        for (length, &count) in (0u32..).zip(&COUNTS[n]) {
            for _ in 0..count {
                let value = symbols[n][index];
                sram8(t + offsets[n] + index as u32, value);
                sram16(packed[n] + 2 * value as u32, (length << 12 | code & 0xfff) as u16);
                index += 1;
                code += 1;
            }
            code <<= 1;
        }
    }
}

/// Encodes NV21 (`width` x `height`, pitch `width` rounded up to 32) into `out`; returns the file's length.
#[inline(never)]
pub(super) fn encode(luma: &[u8], chroma: &[u8], width: usize, height: usize, quality: u8, out: &mut [u8]) -> Result<usize, JpegError> {
    let pitch = width.next_multiple_of(32);
    let capacity = out.len() & !31;
    let aligned = |p: &[u8]| (p.as_ptr() as usize).is_multiple_of(32);
    if width < 16 || height < 16 || (width | height) & 1 != 0 || width > 2048 || height > 1536 || capacity < 4096
        || luma.len() < pitch * height || chroma.len() < pitch * height / 2 || !aligned(luma) || !aligned(chroma) || !aligned(out)
    {
        return Err(JpegError::TooBig);
    }
    start_engine();
    encoder_tables(quality);
    let to = out.as_mut_ptr();
    unsafe {
        sys::apx_dma_clean(luma.as_ptr().cast(), pitch * height);
        sys::apx_dma_clean(chroma.as_ptr().cast(), pitch * height / 2);
        sys::apx_dma_invalidate(to.cast(), capacity);
    }
    let size = (width as u32) << 16 | height as u32;
    write(JD, 0x0040ec01 | 8 << 23);
    write(JD + 0xc, size);
    write(JD + 0x78, size);
    write(JD + 0x7c, 0x10000);
    write(JD + 0x80, 0x10000);
    write(JD + 0x3c, 0x80000055);
    write(JD + 0xb0, 0xffffffff);
    write(JD + 0x30, 0x03000258);
    write(JD + 0x10, to as u32);
    write(JD + 0x14, (to as u32 + capacity as u32) | 0x30000000);
    write(JD + 0x20, luma.as_ptr() as u32);
    write(JD + 0x24, chroma.as_ptr() as u32);
    set(JD, 0x100);
    write(JD + 0xa4, 8);
    write(JD + 0xa4, 800);
    let mut done = finish(true);
    let end = read(JD + 0x1c).wrapping_sub(to as u32) as usize;
    stop_engine();
    unsafe { sys::apx_dma_invalidate(to.cast(), capacity) };
    if done.is_ok() && !(4..=capacity).contains(&end) {
        done = Err(JpegError::TooBig);
    }
    done?;
    // The end given is rounded up to eight bytes.
    let mut n = end;
    while n >= 4 && end - n < 7 && out[n - 2..n] != [0xff, 0xd9] {
        n -= 1;
    }
    if out[..2] != [0xff, 0xd8] || out[n - 2..n] != [0xff, 0xd9] {
        return Err(JpegError::Hardware);
    }
    Ok(n)
}
