//! A game's picture made for the screen in the panel's order, in two ways, to compare their times: NV21, as DOOM's port does it (its
//! `convert_view`, firmware/port/i_system_jt5295.c in the fork), and colour numbers for an overlay. 120 columns of 160 half-words, two equal
//! colour numbers each, become 320 columns of 216 rows.
const COLUMNS: usize = 120;
const VIEW: usize = 216;
const BAND: usize = 32;
/// Bytes from line to line of the overlay (it has no register for it) and of the NV21 planes.
pub const OVERLAY_PITCH: usize = VIEW;
pub const PITCH: usize = 224;

pub struct Tables {
    pub luma: [u8; 256],
    pub chroma: [u16; 256],
}

/// For each band of rows and source column: the place of its first row, the line that shows it first, how many show it.
#[inline(always)]
fn walk(mut each: impl FnMut(&[usize; BAND], usize, usize, usize, usize, usize)) {
    for top in (0..VIEW).step_by(BAND) {
        let rows = (VIEW - top).min(BAND);
        let mut at = [0; BAND];
        for (r, a) in at[..rows].iter_mut().enumerate() {
            *a = (top + r) * 160 / VIEW * COLUMNS;
        }
        for w in 0..COLUMNS {
            let x = w / 3 * 8 + [0, 3, 6][w % 3];
            each(&at, rows, top, w, x, [3, 3, 2][w % 3]);
        }
    }
}

/// # Safety
/// `from` has 120 x 160 half-words, `y` and `vu` [`PITCH`] bytes for each of 320 and 160 lines, all aligned to words.
pub unsafe fn nv21(from: *const u16, t: &Tables, y: *mut u8, vu: *mut u8) {
    walk(|at, rows, top, w, x, n| unsafe {
        let s = from.add(w);
        let dy = y.add((319 - x) * PITCH + top).cast::<u32>();
        let dc = vu.add((159 - (x + 1) / 2) * PITCH + top).cast::<u32>();
        for r in (0..rows).step_by(4) {
            let [a, b, c, d] = [0, 1, 2, 3].map(|i| (*s.add(*at.get_unchecked(r + i)) & 255) as usize);
            let luma = t.luma[a] as u32 | (t.luma[b] as u32) << 8 | (t.luma[c] as u32) << 16 | (t.luma[d] as u32) << 24;
            let chroma = t.chroma[a] as u32 | (t.chroma[c] as u32) << 16;
            let p = dy.add(r / 4);
            p.write(luma);
            p.sub(PITCH / 4).write(luma);
            if n == 3 {
                p.sub(PITCH / 2).write(luma);
            }
            dc.add(r / 4).write(chroma);
            if w % 3 == 0 {
                dc.add(r / 4).sub(PITCH / 4).write(chroma);
            }
        }
    });
}

/// # Safety
/// `from` as for [`nv21`], `to` [`OVERLAY_PITCH`] bytes for each of 320 lines, aligned to words.
pub unsafe fn overlay(from: *const u16, to: *mut u8) {
    walk(|at, rows, top, w, x, n| unsafe {
        let s = from.add(w);
        let line = to.add((319 - x) * OVERLAY_PITCH + top).cast::<u32>();
        for r in (0..rows).step_by(4) {
            let [a, b, c, d] = [0, 1, 2, 3].map(|i| *s.add(*at.get_unchecked(r + i)) as u32 & 255);
            let mut four = a | b << 8 | c << 16 | d << 24;
            if d == 255 {
                four -= 1 << 24; // 255 in the last place would be the mark of a run
            }
            let p = line.add(r / 4);
            p.write(four);
            p.sub(OVERLAY_PITCH / 4).write(four);
            if n == 3 {
                p.sub(OVERLAY_PITCH / 2).write(four);
            }
        }
    });
}
