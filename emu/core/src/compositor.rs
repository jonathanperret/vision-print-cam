//! The compositor (`0xc800`..): the main picture, the two overlays and the pixels it gives the screen's controller; and the run-length encoder at `0xd000`, which
//! packs overlays. As measured or seen on the camera (docs/hardware/soc/display.md, copy.md; `rust-sdk/compositor`), for every program. One idea
//! explains the twelve pages photographed there: each source is a stream of pixels, of which an output line takes only as many as it shows. What
//! was not tried on the camera is logged once.
use crate::{elog, soc::clamp8, Emu, Host, Region};
use alloc::{vec, vec::Vec};

/// Ends of a frame, as the driver sees them.
enum End {
    Sent,
    /// The compositor ran out of pixels: bit 7 of 0xa804, and never bit 0 of 0xc80c (seen when enlarging).
    Error,
}

/// The place in memory of the pixels one after the other: `across` for each pixel of a line of `length`, `down` for each line.
struct Walk {
    start: i64,
    across: i64,
    down: i64,
    length: i64,
}
impl Walk {
    /// `left` is the address of the plane's first cell, a plane of `w` x `h` cells of `cell` bytes.
    fn new(order: u32, left: u32, w: u32, h: u32, cell: u32, pitch: u32) -> Self {
        let (w, h, cell, pitch) = (w as i64, h as i64, cell as i64, pitch as i64);
        let right = matches!(order, 2 | 3 | 4 | 7);
        let bottom = matches!(order, 1 | 3 | 5 | 7);
        let x = if right { -cell } else { cell };
        let y = if bottom { -pitch } else { pitch };
        let start = left as i64 + if right { (w - 1) * cell } else { 0 } + if bottom { (h - 1) * pitch } else { 0 };
        let (across, down, length) = if order < 4 { (x, y, w) } else { (y, x, h) };
        Walk { start, across, down, length: length.max(1) }
    }
    fn at(&self, n: i64) -> i64 {
        self.start + n / self.length * self.down + n % self.length * self.across
    }
}

/// An overlay's bytes, runs undone: a word whose last byte is `ff` is a run of its first half-word + 1 times its third byte.
struct Bytes<'a> {
    data: &'a [u8],
    word: [u8; 4],
    left: u32,
    run: bool,
}
impl<'a> Bytes<'a> {
    fn new(data: &'a [u8]) -> Self {
        Bytes { data, word: [0; 4], left: 0, run: false }
    }
}
impl Iterator for Bytes<'_> {
    type Item = u8;
    #[inline]
    fn next(&mut self) -> Option<u8> {
        if self.left == 0 {
            let (word, rest) = self.data.split_first_chunk::<4>()?;
            (self.data, self.word, self.run) = (rest, *word, word[3] == 0xff);
            self.left = if self.run { u16::from_le_bytes([word[0], word[1]]) as u32 + 1 } else { 4 };
        }
        self.left -= 1;
        Some(if self.run { self.word[2] } else { self.word[3 - self.left as usize] })
    }
}

/// (width, height) of a size register, (h - 1) << 16 | (w - 1).
fn size(v: u32) -> (u32, u32) {
    ((v & 0xffff) + 1, (v >> 16) + 1)
}
/// (x, y) of a place register, signed halves.
fn place(v: u32) -> (i32, i32) {
    ((v & 0xffff) as i16 as i32, (v >> 16) as i16 as i32)
}

impl<H: Host> Emu<H> {
    /// The controller was told to send a frame.
    pub(crate) fn lcd_frame(&mut self) {
        let (on, parts) = (self.sprv[0xc800], self.sprv[0xc818]);
        if on & 1 == 0 || parts & 7 == 0 {
            if self.log_once(12, self.pc) {
                elog!(self, "LCD frame trigger with the compositor off or nothing to show (COMP_CON (c800)={on:x} COMP_PARTS (c818)={parts:x}): not modelled, ignored");
            }
            return;
        }
        let (w, h) = size(self.sprv[0xc810]);
        if w > 1024 || h > 1024 {
            if self.log_once(13, self.pc) {
                elog!(self, "LCD frame of {w}x{h}: ignored");
            }
            return;
        }
        self.compositor_unknown(parts);
        let mut out = vec![0u16; (w * h) as usize]; // black where there is nothing (seen: beside a smaller picture, under an overlay alone)
        let mut end = End::Sent;
        if parts & 1 != 0 {
            end = match self.main_picture(parts, w, h, &mut out) {
                Some(end) => end,
                None => return,
            };
        }
        if let End::Error = end {
            // as read on the camera after enlarging with the small size in 0xc820. Which pixels went out before is not known: none do here.
            self.dma_busy = false;
            self.lcd_flags |= 0x88;
            self.sprv[0xc80c] = 0x200;
            self.sprv[0xc800] &= !2;
            return;
        }
        for layer in 0..2 {
            if parts & 2 << layer != 0 {
                self.overlay(layer, w, h, &mut out);
            }
        }
        // 0xa85c bit 31: the stock firmware sets it (0x82100008) and keeps the panel's inversion on (its panel table ends with 0x21), and the owner
        // saw true colours with it, inverted ones from bytes sent with the same table: so it is taken to invert every pixel (inferred).
        let packing = self.sprv[0xa85c];
        if packing & 0x7fff_ffff != 0x0210_0008 && self.log_once(15, packing) {
            elog!(self, "LCD packing word LCD_PACK (a85c)={packing:08x} is neither ours nor the stock firmware's: treated the same");
        }
        let invert = if packing & 0x8000_0000 != 0 { 0xffff } else { 0 };
        let sent = (self.sprv[0xa854].wrapping_add(1) / 2).min(w * h);
        let data = self.rs_is_data();
        if !data && self.log_once(92, 0) {
            elog!(self, "frame sent as commands: PE2 is low. The panel takes the pixels' bytes for commands, and no picture comes of them: PE2 must be high when a frame starts");
        }
        // with the pins not the controller's, the frame goes out in its time and nothing reaches the panel
        if self.routed_or_said(&crate::wiring::SCREEN_PINS) {
            for &pixel in &out[..sent as usize] {
                let pixel = (pixel ^ invert) as u32;
                self.panel_byte(pixel >> 8, data);
                self.panel_byte(pixel & 255, data);
            }
            self.frame_seen_or_not();
        }
        self.frames_dma += 1;
        // One byte per LCD clock. A whole screen takes 11.8 ms at divider 11, in every order, with overlays or without (measured).
        let divider = (self.sprv[0x887c] >> 2) + 1;
        self.dma_busy = true;
        self.dma_done_ps = self.now_ps() + 2 * sent as u64 * divider as u64 * self.period_ps as u64;
    }

    /// Says once what a frame uses that is not modelled.
    fn compositor_unknown(&mut self, parts: u32) {
        let colours = self.sprv[0xc81c];
        let says = [
            (parts & 0x80 == 0 && parts & 1 != 0, "without the scaler, bit 7 (scrambled rows on another camera): as with it"),
            (parts & 0x10 != 0, "the place in c860 on a background, bit 4: left out"),
            (parts & 0x1800 != 0, "bit 11 or 12 (light blue a little bluer on the camera): left out"),
            (parts & 0x2000 != 0 && self.sprv[0xc838] != 0x4000, "the colour adjustment, bit 13, with c838 other than the usual 4000: left out"),
            (parts & 0x4000 != 0, "the gamma tables, bit 14: left out"),
            (parts & 0x10_0000 != 0, "the matrix c86c.., bit 20: left out"),
            (parts >> 15 & 15 != 10, "an output format other than a: as RGB565"),
            (parts & 0x8_0000 != 0 && (self.sprv[0xc864], self.sprv[0xc868]) != (0, 0), "bit 19 with c864, c868 set: no colours, as without them"),
            (parts & 1 != 0 && colours != 0x707 && colours != 0, "c81c neither 707 nor 0: as 707"),
        ];
        for (n, (used, what)) in says.into_iter().enumerate() {
            if used && self.log_once(52, n as u32 | 0x100) {
                elog!(self, "compositor, COMP_PARTS (c818)={parts:x} COMP_1C (c81c)={colours:x}: {what}");
            }
        }
    }

    /// The main picture, NV21. `None`: nothing goes out at all.
    fn main_picture(&mut self, parts: u32, w: u32, h: u32, out: &mut [u16]) -> Option<End> {
        let order = parts >> 8 & 7;
        // Never set (0): a program that sends whole screens only.
        let sized = |v: u32, or: (u32, u32)| if v == 0 { or } else { size(v) };
        let (pw, ph) = sized(self.sprv[0xc820], if order < 4 { (w, h) } else { (h, w) });
        let turned = if order < 4 { (pw, ph) } else { (ph, pw) };
        let (before, after) = (sized(self.sprv[0xc928], turned), sized(self.sprv[0xc92c], turned));
        let (px, py) = place(self.sprv[0xc824]);
        if px < 0 || py < 0 || px >= w as i32 || py >= h as i32 {
            if self.log_once(53, self.sprv[0xc824]) {
                elog!(self, "main picture at {px},{py}, outside of what goes out ({w}x{h}): not tried on the camera, not shown");
            }
            return Some(End::Sent);
        }
        let (px, py) = (px as u32, py as u32);
        if order == 6 {
            if self.log_once(54, 0) {
                elog!(self, "compositor order 6: coloured bars on the camera, not understood; black here");
            }
            return Some(End::Sent);
        }
        let (across, down) = (after.0.min(w - px), after.1.min(h - py));
        if before != after && self.log_once(55, self.sprv[0xc928] ^ self.sprv[0xc92c].rotate_left(8)) {
            elog!(self, "scaler asked for {}x{} to {}x{}: nothing is scaled, as on the camera", before.0, before.1, after.0, after.1);
        }
        let ratio = (before.0 / pw).max(before.1 / ph);
        if pw * ph < across * down || ratio >= 3 {
            if self.log_once(56, self.sprv[0xc820]) {
                elog!(self, "compositor error: {pw}x{ph} pixels in memory (COMP_SIZE (c820)), {}x{} before the scaler (COMP_SCAISIZE (c928)), {across}x{down} to show", before.0, before.1);
            }
            return Some(End::Error);
        }
        // In memory and out agree when what goes out is the picture as it lies (orders 0 to 3) or turned (4 to 7): so the reference's landscape picture in
        // the panel's order, 320 x 240 in memory and 240 x 320 out with order 4.
        if turned != after {
            if self.log_once(57, self.sprv[0xc820] ^ self.sprv[0xc92c].rotate_left(8)) {
                elog!(self, "compositor sizes that do not match: {pw}x{ph} in memory (COMP_SIZE (c820)), order {order}, {}x{} out (COMP_SCAOSIZE (c92c)): lines taken one after the other", after.0, after.1);
            }
        }
        // The addresses are those of the pixel read first; from the right, of a line's last byte, and only their multiple of 32 counts (seen).
        let (pitch, cpitch) = (self.sprv[0xc82c].wrapping_mul(4), self.sprv[0xc834].wrapping_mul(4));
        let left = |address: u32, pitch: u32, lines: u32| {
            let address = if matches!(order, 2 | 3 | 4 | 7) { address.wrapping_sub(pw - 1) & !31 } else { address };
            if matches!(order, 1 | 3 | 5 | 7) { address.wrapping_sub((lines - 1).wrapping_mul(pitch)) } else { address }
        };
        let (y, c) = (left(self.sprv[0xc828], pitch, ph), left(self.sprv[0xc830], cpitch, (ph / 2).max(1)));
        let (Some(luma), Some(chroma)) = (self.locate(y, 1, false), self.locate(c, 1, false)) else {
            if self.log_once(13, self.pc) {
                elog!(self, "LCD frame with bad planes (Y {y:08x} VU {c:08x} pitch {pitch}, {pw}x{ph}): ignored");
            }
            return None;
        };
        self.dma_aligned("the compositor's plane of brightness", 0xc828, y, 32);
        if self.sprv[0xc81c] != 0 && parts & 0x8_0000 == 0 {
            self.dma_aligned("the compositor's plane of colour", 0xc830, c, 32);
        }
        for ((region, at), length) in [(&luma, pitch.wrapping_mul(ph)), (&chroma, cpitch.wrapping_mul(ph / 2))] {
            if matches!(region, Region::Ddr) {
                self.dma_reads("screen", crate::DDR_BASE + *at as u32, length);
            }
        }
        let grey = parts & 0x8_0000 != 0 || self.sprv[0xc81c] == 0;
        let (yw, cw) = (Walk::new(order, luma.1 as u32, pw, ph, 1, pitch), Walk::new(order, chroma.1 as u32, (pw / 2).max(1), (ph / 2).max(1), 2, cpitch));
        let (yr, cr) = (self.region(&luma.0), self.region(&chroma.0));
        let byte = |from: &[u8], at: i64| usize::try_from(at).ok().and_then(|at| from.get(at)).copied().unwrap_or(0) as i32;
        for row in 0..down {
            let line = &mut out[((py + row) * w + px) as usize..][..across as usize];
            // the colours' stream: half as many pairs, a line of them for two (inferred from the colours of the pages with sizes that do not match)
            let (from, pairs) = (row as i64 * across as i64, (row / 2) as i64 * (after.0 / 2) as i64);
            for (x, pixel) in line.iter_mut().enumerate() {
                let yy = byte(yr, yw.at(from + x as i64));
                let pair = cw.at(pairs + x as i64 / 2);
                let (v, u) = if grey { (0, 0) } else { (byte(cr, pair) - 128, byte(cr, pair + 1) - 128) };
                // full-range BT.601, V first
                let r = clamp8(yy + ((359 * v) >> 8));
                let g = clamp8(yy - ((88 * u + 183 * v) >> 8));
                let b = clamp8(yy + ((454 * u) >> 8));
                *pixel = ((r >> 3) << 11 | (g >> 2) << 5 | (b >> 3)) as u16;
            }
        }
        Some(End::Sent)
    }

    /// One of the two overlays, a byte a pixel. Its registers, from the stock driver (0x0202eaf8..0x0202ec8c): size, place, address, length - 1 at
    /// 0xc83c and 0xc84c. Its palette, 256 words at 0x50000 and 0x50400: RGB565, and how opaque in byte 2, 0 to 31 (seen; a linear mix is inferred).
    fn overlay(&mut self, layer: usize, w: u32, h: u32, out: &mut [u16]) {
        let base = 0xc83c + 0x10 * layer;
        let ((lw, lh), (x, y), at) = (size(self.sprv[base]), place(self.sprv[base + 4]), self.sprv[base + 8]);
        let length = self.sprv[base + 12].wrapping_add(1);
        let options = self.sprv[0xc85c] >> (16 * layer) & 0xffff;
        if options & 0x20 != 0 {
            return; // seen: it does not show
        }
        if options & !0x0f != 0 && self.log_once(58, options) {
            elog!(self, "overlay {layer}: options COMP_5C (c85c)={options:x}, what they do is not known: nothing here");
        }
        if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
            if self.log_once(59, self.sprv[base + 4]) {
                elog!(self, "overlay {layer} at {x},{y}, not inside of what goes out ({w}x{h}): not shown, as on the camera");
            }
            return;
        }
        let (x, y) = (x as u32, y as u32);
        let (across, down) = (lw.min(w - x), lh.min(h - y));
        if (across, down) != (lw, lh) && self.log_once(60, self.sprv[base]) {
            elog!(self, "overlay {layer}, {lw}x{lh} at {x},{y}, goes over the edge of what goes out ({w}x{h}): each line starts where the one before stopped, as on the camera");
        }
        self.dma_reads("compositor", at, length);
        let (Some(data), Some(palette)) = (self.mem(at, length), self.mem(0x5_0000 + 0x400 * layer as u32, 1024)) else {
            if self.log_once(61, at) {
                elog!(self, "overlay {layer}: {length} bytes at {at:08x} are not in memory: not shown");
            }
            return;
        };
        let mut bytes = Bytes::new(data);
        let mut short = false;
        'lines: for row in 0..down {
            for pixel in &mut out[((y + row) * w + x) as usize..][..across as usize] {
                let Some(index) = bytes.next() else {
                    short = true;
                    break 'lines;
                };
                let e = &palette[index as usize * 4..][..4];
                let (top, opaque) = (u16::from_le_bytes([e[0], e[1]]) as u32, (e[2] & 0x1f) as u32);
                let below = *pixel as u32;
                let mix = |shift: u32, mask: u32| ((top >> shift & mask) * opaque + (below >> shift & mask) * (31 - opaque)) / 31 << shift;
                *pixel = match opaque {
                    0 => continue,
                    31 => top as u16,
                    _ => (mix(11, 31) | mix(5, 63) | mix(0, 31)) as u16,
                };
            }
        }
        if short && self.log_once(62, at) {
            elog!(self, "overlay {layer}: its {length} bytes end before its {lw}x{lh} pixels: the rest left clear, not tried on the camera");
        }
    }

    // ---- the run-length encoder at 0xd000, which packs runs of equal bytes (the stock firmware's 0x0202df14)

    /// Its registers. True when `s` is one that needs more than storing.
    pub(crate) fn run_length_write(&mut self, s: u32, v: u32) -> bool {
        match s {
            0xd014 => {
                self.run_length_poll();
                self.sprv[0xd014] &= !(v & 3);
            }
            0xd018 => {
                let starts = v & 3 == 3 && self.sprv[0xd018] & 2 == 0;
                self.sprv[0xd018] = v;
                if starts && self.clocked(crate::wiring::Peripheral::RunLength) {
                    self.run_length_encode();
                }
            }
            0xd000..=0xd010 => self.sprv[s as usize] = v,
            _ => return false,
        }
        true
    }
    pub(crate) fn run_length_poll(&mut self) {
        if let Some((_, state)) = self.run_length_done_ps.filter(|&(t, _)| self.now_ps() >= t) {
            self.run_length_done_ps = None;
            self.sprv[0xd014] |= state;
            self.sprv[0xd018] &= !2;
        }
    }
    fn run_length_encode(&mut self) {
        let (from, words, to, room) = (self.sprv[0xd000], self.sprv[0xd004], self.sprv[0xd008], self.sprv[0xd010] as usize);
        let backwards = self.sprv[0xd018] & 0x10 != 0;
        let bytes = words.wrapping_mul(4);
        let first = if backwards { from.wrapping_add(4).wrapping_sub(bytes) } else { from };
        self.dma_reads("the run-length encoder (d000)", first, bytes);
        let mut packed: Vec<u8> = Vec::new();
        let read = self.mem(first, bytes).map(|source| {
            let word = |i: usize| -> [u8; 4] {
                let i = if backwards { words as usize - 1 - i } else { i };
                let mut word = [source[4 * i], source[4 * i + 1], source[4 * i + 2], source[4 * i + 3]];
                if backwards {
                    word.reverse(); // the pixels' order is turned round (seen)
                }
                word
            };
            let mut i = 0;
            while i < words as usize {
                let one = word(i);
                let mut n = 1;
                if one == [one[0]; 4] {
                    // 0x4000 words: the longest run its two bytes can hold (inferred)
                    while n < 0x4000 && i + n < words as usize && word(i + n) == one {
                        n += 1;
                    }
                }
                // two words are enough: gives the length measured on the camera, 1444 bytes for the test overlay
                if n > 1 {
                    let length = ((4 * n - 1) as u16).to_le_bytes();
                    packed.extend([length[0], length[1], one[0], 0xff]);
                } else {
                    packed.extend(one);
                }
                i += n;
            }
        });
        let fits = packed.len() <= 4 * room;
        packed.truncate(4 * room);
        let written = match self.mem_mut(to, packed.len() as u32) {
            Some(out) => {
                out.copy_from_slice(&packed);
                true
            }
            None => false,
        };
        let good = read.is_some() && fits && written;
        if !good && self.log_once(63, to) {
            elog!(self, "the run-length encoder (d000): {words} words at {from:08x} do not fit in {room} at {to:08x}, or are not in memory: failure (inferred)");
        }
        self.sprv[0xd00c] = packed.len() as u32 / 4;
        // about 15 ns a byte: 1024 bytes took 1 tick, 4032 took 2
        self.run_length_done_ps = Some((self.now_ps() + 15_000 * bytes as u64, if good { 1 } else { 2 }));
    }
}
