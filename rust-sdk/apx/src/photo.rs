//! From a 640 x 480 photo to the stock print buffer: computation only. The stock firmware decodes its JPEG straight to 512 x 384 and
//! stretches the contrast of the brightness plane (0x0204ba54); here the picture comes from the capture block, so a bilinear scaling by 4/5
//! takes the decoder's place. The gray print path does the rest: no halftone, no sharpening.

const SOURCE_WIDTH: usize = 640;
const SOURCE_HEIGHT: usize = 480;
pub const WIDTH: usize = 512;
pub const HEIGHT: usize = 384;

/// Output pixel (t, k) samples the source at (1.25 t + 0.125, 1.25 k + 0.125), the centre of its footprint, with 8-bit fractions.
fn scale_4_5(luma: &[u8; SOURCE_WIDTH * SOURCE_HEIGHT], out: &mut [u8; WIDTH * HEIGHT]) {
    for (k, out) in out.chunks_exact_mut(WIDTH).enumerate() {
        let sy = k * 320 + 32;
        let (rows, fy) = (&luma[(sy >> 8) * SOURCE_WIDTH..][..2 * SOURCE_WIDTH], (sy & 255) as u32);
        let (r0, r1) = rows.split_at(SOURCE_WIDTH);
        for (t, o) in out.iter_mut().enumerate() {
            let sx = t * 320 + 32;
            let (x, fx) = (sx >> 8, (sx & 255) as u32);
            let mix = |r: &[u8]| r[x] as u32 * (256 - fx) + r[x + 1] as u32 * fx;
            *o = ((mix(r0) * (256 - fy) + mix(r1) * fy + 32768) >> 16) as u8;
        }
    }
}

/// [`stock_stretch`] over `part` of rows of `pitch` bytes: only the picture counts, not the white around it.
#[cfg(feature = "jpeg")]
pub fn stretch_part(page: &mut [u8], pitch: usize, part: crate::jpeg::Rect) {
    // the histogram of the part alone: its rows are moved together, stretched, and put back
    let (w, h) = (part.w, part.h);
    for y in 0..h {
        let from = (part.y + y) * pitch + part.x;
        page.copy_within(from..from + w, y * w);
    }
    stock_stretch(&mut page[..w * h]);
    for y in (0..h).rev() {
        page.copy_within(y * w..(y + 1) * w, (part.y + y) * pitch + part.x);
    }
    for (y, row) in page.chunks_exact_mut(pitch).enumerate() {
        if y < part.y || y >= part.y + h {
            row.fill(255);
        } else {
            row[..part.x].fill(255);
            row[part.x + w..].fill(255);
        }
    }
}

/// Stock 0x0204ba54: leaves out the darkest and the brightest 2 %, and spreads the rest over 20..=235.
fn stock_stretch(buffer: &mut [u8]) {
    let mut hist = [0u32; 64];
    for &v in buffer.iter() {
        hist[v as usize >> 2] += 1;
    }
    let cut = 2 * buffer.len() as u32 / 100;
    let mut sum = 0;
    let mut over = |i: &usize| {
        sum += hist[*i];
        sum > cut
    };
    let low = (0..64).find(&mut over).map_or(255, |i| 4 * i as u32);
    sum = 0;
    let mut over = |i: &usize| {
        sum += hist[*i];
        sum > cut
    };
    let high = (0..64).rev().find(&mut over).map_or(0, |i| 4 * i as u32 + 3);
    let range = high.wrapping_sub(low).max(1); // wraps when low > high, as in the stock code: then every byte gives 20
    let (offset, half) = (range.wrapping_add(5) / 10, range >> 1);
    let mut table = [0u8; 256];
    for (byte, out) in table.iter_mut().enumerate() {
        let v = (byte as u32).wrapping_sub(low).wrapping_add(offset) as i32;
        let v = if v < 0 { 0 } else if v > range as i32 { range } else { v as u32 };
        *out = (v.wrapping_mul(215).wrapping_add(half) / range + 20).clamp(20, 235) as u8;
    }
    for v in buffer {
        *v = table[*v as usize];
    }
}

/// `out` in the print head's layout: row k is dot k, column t the t-th line.
pub fn to_page(luma: &[u8; SOURCE_WIDTH * SOURCE_HEIGHT], out: &mut [u8; WIDTH * HEIGHT]) {
    scale_4_5(luma, out);
    stock_stretch(out);
}
