//! From palette indices to NV21, the form in which the SDK's compositor takes a picture: a plane of brightness, then V, U pairs, one for
//! each 2 x 2 pixels (their mean). Computation only; tested on the computer: `rustc --test -O nv21.rs`.
//!
//! This runs for every frame of every program, so it goes by what the CPU charges (re/cpu.md): a load or store takes three cycles whatever its
//! size, sums and shifts one. Hence pixels by fours, one table for the three components, and nothing computed again for four by two
//! pixels like those just before, as in any even area.

/// A colour's Y in bits 0..8, V in 10..18, U in 20..28: four of them can be added without running into each other.
pub type Table = [u32; 256];

pub const fn entry(y: u8, u: u8, v: u8) -> u32 {
    y as u32 | (v as u32) << 10 | (u as u32) << 20
}

/// Four pixels of two rows: their brightness, and two V, U pairs.
#[inline(always)]
fn block(table: &Table, upper: u32, lower: u32) -> (u32, u32, u32) {
    let at = |w: u32, shift: u32| table[(w >> shift & 255) as usize];
    let row = |p: u32, q: u32, r: u32, s: u32| p & 255 | (q & 255) << 8 | (r & 255) << 16 | s << 24;
    // the mean of V is in bits 12..20 of the sum, that of U in 22..30
    let pair = |sum: u32| sum >> 12 & 0xff | sum >> 14 & 0xff00;
    let (a, b, c, d) = (at(upper, 0), at(upper, 8), at(upper, 16), at(upper, 24));
    let above = row(a, b, c, d);
    if upper == lower {
        return (above, above, pair((a + b) * 2) | pair((c + d) * 2) << 16);
    }
    let (e, f, g, h) = (at(lower, 0), at(lower, 8), at(lower, 16), at(lower, 24));
    (above, row(e, f, g, h), pair(a + b + e + f) | pair(c + d + g + h) << 16)
}

/// `W` words (four pixels each) a row. All are little endian words, as on the camera. `src` and `y`: whole pairs of rows; `vu`: half as much.
pub fn convert<const W: usize>(table: &Table, src: &[u32], y: &mut [u32], vu: &mut [u32]) {
    let (mut upper, mut lower) = (0, 0);
    let mut last = block(table, 0, 0);
    let rows = src.chunks_exact(2 * W).zip(y.chunks_exact_mut(2 * W)).zip(vu.chunks_exact_mut(W));
    for ((s, y), vu) in rows {
        let ((s0, s1), (y0, y1)) = (s.split_at(W), y.split_at_mut(W));
        for ((((&p, &q), y0), y1), vu) in s0.iter().zip(s1).zip(y0).zip(y1).zip(vu) {
            if p != upper || q != lower {
                (upper, lower) = (p, q);
                last = block(table, p, q);
            }
            (*y0, *y1, *vu) = last;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const W: usize = 320;
    const H: usize = 240;

    /// The conversion as it was, byte by byte.
    fn plain(l: &[[u8; 3]; 256], s: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let y = s.iter().map(|&p| l[p as usize][0]).collect();
        let mut vu = vec![0; W * H / 2];
        for r in 0..H / 2 {
            for c in 0..W / 2 {
                let at = |dy: usize, dx: usize, k: usize| l[s[(2 * r + dy) * W + 2 * c + dx] as usize][k] as u32;
                for (o, k) in [(0, 2), (1, 1)] {
                    vu[r * W + 2 * c + o] = ((at(0, 0, k) + at(0, 1, k) + at(1, 0, k) + at(1, 1, k)) >> 2) as u8;
                }
            }
        }
        (y, vu)
    }
    fn words(b: &[u8]) -> Vec<u32> {
        b.as_chunks::<4>().0.iter().map(|&w| u32::from_le_bytes(w)).collect()
    }
    fn same(l: &[[u8; 3]; 256], s: &[u8]) {
        let table: Table = core::array::from_fn(|i| entry(l[i][0], l[i][1], l[i][2]));
        let (mut y, mut vu) = (vec![0; W * H / 4], vec![0; W * H / 8]);
        convert::<{ W / 4 }>(&table, &words(s), &mut y, &mut vu);
        let (py, pvu) = plain(l, s);
        assert!(y == words(&py), "brightness");
        assert!(vu == words(&pvu), "colour");
    }

    #[test]
    fn as_byte_by_byte() {
        let mut r = 1u32;
        let mut next = || {
            r ^= r << 13;
            r ^= r >> 17;
            r ^= r << 5;
            r >> 9
        };
        for round in 0..40 {
            // any colours, and the extremes, where a sum could run into its neighbour
            let l: [[u8; 3]; 256] = core::array::from_fn(|_| core::array::from_fn(|_| if round % 2 == 0 { next() as u8 } else { [0, 255][next() as usize & 1] }));
            // noise; runs of any length; stripes; one colour
            let mut s = vec![0u8; W * H];
            let (mut left, mut c) = (0, 0);
            for (i, p) in s.iter_mut().enumerate() {
                if left == 0 {
                    left = [1, 1 + next() % 23, 1 + i as u32 % 2, u32::MAX][round / 2 % 4];
                    c = next() as u8;
                }
                left -= 1;
                *p = c;
            }
            same(&l, &s);
            // and rows two by two alike
            for r in (0..H).step_by(2) {
                s.copy_within(r * W..(r + 1) * W, (r + 1) * W);
            }
            same(&l, &s);
        }
        same(&[[255; 3]; 256], &vec![255; W * H]);
    }
}
