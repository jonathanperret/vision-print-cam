//! A JPEG file's header, the preview of the stock firmware, Exif read and written. Every length from the file is checked.
use super::{DateTime, IN_BYTES, Info, JpegError, Source};

pub(super) const MAX_SIDE: u32 = 16384;

#[derive(Clone, Copy)]
pub(super) struct Huffman {
    pub counts: [u8; 16],
    pub symbols: [u8; 256],
    pub n: u16,
}

#[derive(Clone, Copy)]
pub(super) struct Component {
    pub id: u8,
    pub h: u8,
    pub v: u8,
    /// Quantizer, DC and AC table numbers.
    pub q: u8,
    pub dc: u8,
    pub ac: u8,
}

pub(super) struct Header {
    pub width: u32,
    pub height: u32,
    pub count: usize,
    pub comp: [Component; 3],
    /// Quantizers in zigzag order.
    pub quant: [[u16; 64]; 4],
    pub dc: [Huffman; 4],
    pub ac: [Huffman; 4],
    pub restart: u32,
    /// Where the coded data starts, from the start of the file.
    pub data: u64,
    pub orientation: u8,
    /// The Exif thumbnail: position and length in the file.
    pub thumbnail: Option<(u64, u64)>,
    pub thumbnail_width: u32,
}

impl Header {
    pub fn info(&self) -> Info {
        Info { width: self.width, height: self.height, orientation: self.orientation, hardware: self.hardware(1) }
    }
    /// Whether the hardware decoder takes this file of `len` bytes.
    pub fn hardware(&self, len: u64) -> bool {
        let c = &self.comp;
        self.count == 3
            && c[0].h == 2
            && (c[0].v == 1 || c[0].v == 2)
            && c[1..].iter().all(|c| c.h == 1 && c.v == 1)
            && c.iter().all(|c| c.dc < 2 && c.ac < 2 && self.quant[c.q as usize].iter().all(|&q| q < 256))
            && c.iter().all(|c| self.dc[c.dc as usize].n <= 12 && self.ac[c.ac as usize].n <= 162)
            && (self.quant[c[1].q as usize] == self.quant[c[2].q as usize] || self.quant[c[0].q as usize] == self.quant[c[1].q as usize]
                || self.quant[c[0].q as usize] == self.quant[c[2].q as usize])
            && self.width <= 2048
            && self.height <= 1536
            && self.width >= 16
            && self.height >= 16
            && len <= (IN_BYTES - 64) as u64
    }
}

fn take<const N: usize>(s: &mut dyn Source, pos: u64) -> Result<[u8; N], JpegError> {
    let mut b = [0; N];
    if s.read_at(pos, &mut b)? != N {
        return Err(JpegError::Damaged);
    }
    Ok(b)
}

fn be16(b: &[u8]) -> u32 {
    (b[0] as u32) << 8 | b[1] as u32
}

/// The header of the JPEG at `base`, `len` bytes long.
pub(super) fn header(s: &mut dyn Source, base: u64, len: u64) -> Result<Header, JpegError> {
    let end = base.saturating_add(len).min(s.size());
    let mut start = [0; 2];
    if s.read_at(base, &mut start)? != 2 || start != [0xff, 0xd8] {
        return Err(JpegError::NotJpeg);
    }
    let zero = Huffman { counts: [0; 16], symbols: [0; 256], n: 0 };
    let mut h = Header {
        width: 0,
        height: 0,
        count: 0,
        comp: [Component { id: 0, h: 0, v: 0, q: 0, dc: 0, ac: 0 }; 3],
        quant: [[0; 64]; 4],
        dc: [zero; 4],
        ac: [zero; 4],
        restart: 0,
        data: 0,
        orientation: 1,
        thumbnail: None,
        thumbnail_width: 160,
    };
    let mut pos = base + 2;
    let mut adobe_rgb = false;
    // Every turn moves forward; a file of nothing but markers ends at `end`.
    loop {
        if pos + 2 > end {
            return Err(JpegError::Damaged);
        }
        let m: [u8; 2] = take(s, pos)?;
        if m[0] != 0xff {
            return Err(JpegError::Damaged);
        }
        match m[1] {
            0xff => {
                pos += 1;
                continue;
            }
            0x01 | 0xd0..=0xd7 => {
                pos += 2;
                continue;
            }
            0x00 | 0xd8 | 0xd9 => return Err(JpegError::Damaged),
            _ => {}
        }
        let marker = m[1];
        let n = be16(&take::<2>(s, pos + 2)?) as u64;
        if n < 2 || pos + 2 + n > end {
            return Err(JpegError::Damaged);
        }
        let (mut at, stop) = (pos + 4, pos + 2 + n);
        pos = stop;
        match marker {
            0xc0 | 0xc1 => {
                if h.count != 0 || stop - at < 6 {
                    return Err(JpegError::Damaged);
                }
                let f: [u8; 6] = take(s, at)?;
                if f[0] != 8 {
                    return Err(JpegError::Unsupported);
                }
                (h.height, h.width) = (be16(&f[1..]), be16(&f[3..]));
                let count = f[5] as usize;
                if h.width == 0 || h.height == 0 || h.width > MAX_SIDE || h.height > MAX_SIDE {
                    return Err(JpegError::TooBig);
                }
                if count != 1 && count != 3 {
                    return Err(JpegError::Unsupported);
                }
                if stop - at != 6 + 3 * count as u64 {
                    return Err(JpegError::Damaged);
                }
                for i in 0..count {
                    let c: [u8; 3] = take(s, at + 6 + 3 * i as u64)?;
                    let (ch, cv) = (c[1] >> 4, c[1] & 15);
                    if !(1..=4).contains(&ch) || !(1..=4).contains(&cv) || c[2] > 3 {
                        return Err(JpegError::Damaged);
                    }
                    h.comp[i] = Component { id: c[0], h: ch, v: cv, q: c[2], dc: 0, ac: 0 };
                }
                h.count = count;
                if count == 1 {
                    // one component: its sampling factors mean nothing
                    (h.comp[0].h, h.comp[0].v) = (1, 1);
                } else {
                    let [y, b, r] = h.comp;
                    let ok = |big: u8, small: u8| big % small == 0 && (big / small).is_power_of_two();
                    if b.h != r.h || b.v != r.v || !ok(y.h, b.h) || !ok(y.v, b.v) {
                        return Err(JpegError::Unsupported);
                    }
                }
            }
            0xc2 => return Err(JpegError::Progressive),
            0xc3 | 0xc5..=0xc7 | 0xc9..=0xcf => return Err(JpegError::Unsupported),
            0xc4 => {
                while at < stop {
                    if stop - at < 17 {
                        return Err(JpegError::Damaged);
                    }
                    let t: [u8; 17] = take(s, at)?;
                    let (class, id) = (t[0] >> 4, (t[0] & 15) as usize);
                    if class > 1 || id > 3 {
                        return Err(JpegError::Damaged);
                    }
                    let (mut count, mut code) = (0usize, 0u32);
                    for (k, &c) in t[1..].iter().enumerate() {
                        code += c as u32;
                        count += c as usize;
                        if code > 1 << (k + 1) {
                            return Err(JpegError::Damaged);
                        }
                        code *= 2;
                    }
                    if count > 256 || (count as u64) > stop - at - 17 {
                        return Err(JpegError::Damaged);
                    }
                    let table = if class == 0 { &mut h.dc[id] } else { &mut h.ac[id] };
                    table.counts.copy_from_slice(&t[1..]);
                    table.n = count as u16;
                    if s.read_at(at + 17, &mut table.symbols[..count])? != count {
                        return Err(JpegError::Damaged);
                    }
                    at += 17 + count as u64;
                }
            }
            0xdb => {
                while at < stop {
                    let [t] = take::<1>(s, at)?;
                    let (wide, id) = (t >> 4, (t & 15) as usize);
                    let size = if wide == 0 { 64 } else { 128 };
                    if wide > 1 || id > 3 || stop - at < 1 + size {
                        return Err(JpegError::Damaged);
                    }
                    let mut b = [0u8; 128];
                    if s.read_at(at + 1, &mut b[..size as usize])? != size as usize {
                        return Err(JpegError::Damaged);
                    }
                    for (k, q) in h.quant[id].iter_mut().enumerate() {
                        *q = if wide == 0 { b[k] as u16 } else { be16(&b[2 * k..]) as u16 };
                        if *q == 0 {
                            return Err(JpegError::Damaged);
                        }
                    }
                    at += 1 + size;
                }
            }
            0xdd => {
                if n != 4 {
                    return Err(JpegError::Damaged);
                }
                h.restart = be16(&take::<2>(s, at)?);
            }
            0xe1 if h.thumbnail.is_none() && stop - at >= 14 => {
                if &take::<6>(s, at)? == b"Exif\0\0" {
                    exif(s, at + 6, stop, &mut h);
                }
            }
            0xee if stop - at >= 12 => {
                let a: [u8; 12] = take(s, at)?;
                adobe_rgb = &a[..5] == b"Adobe" && a[11] == 0;
            }
            0xda => {
                if h.count == 0 || n < 3 {
                    return Err(JpegError::Damaged);
                }
                let [ns] = take::<1>(s, at)?;
                if ns as usize != h.count {
                    return Err(JpegError::Unsupported); // several scans
                }
                if n != 6 + 2 * ns as u64 {
                    return Err(JpegError::Damaged);
                }
                for i in 0..h.count {
                    let c: [u8; 2] = take(s, at + 1 + 2 * i as u64)?;
                    let comp = &mut h.comp[i];
                    (comp.dc, comp.ac) = (c[1] >> 4, c[1] & 15);
                    if c[0] != comp.id || comp.dc > 3 || comp.ac > 3 {
                        return Err(JpegError::Unsupported);
                    }
                    if h.quant[comp.q as usize][0] == 0 || h.dc[comp.dc as usize].n == 0 || h.ac[comp.ac as usize].n == 0 {
                        return Err(JpegError::Damaged);
                    }
                }
                if adobe_rgb && h.count == 3 {
                    return Err(JpegError::Unsupported);
                }
                h.data = stop - base;
                return Ok(h);
            }
            _ => {}
        }
    }
}

/// Orientation and thumbnail from the TIFF structure at `tiff..end`. A bad one is ignored.
fn exif(s: &mut dyn Source, tiff: u64, end: u64, h: &mut Header) {
    let Ok(head) = take::<8>(s, tiff) else { return };
    let little = match &head[..2] {
        b"II" => true,
        b"MM" => false,
        _ => return,
    };
    let u16_at = |b: &[u8]| if little { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) } as u32;
    let u32_at = |b: &[u8]| if little { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } else { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) };
    let mut ifd = u32_at(&head[4..]) as u64;
    for level in 0..2 {
        if ifd < 8 || tiff + ifd + 2 > end {
            return;
        }
        let Ok(n) = take::<2>(s, tiff + ifd) else { return };
        let n = u16_at(&n).min(64) as u64;
        let (mut thumb, mut size) = (0, 0);
        for i in 0..n {
            let at = tiff + ifd + 2 + 12 * i;
            if at + 12 > end {
                return;
            }
            let Ok(e) = take::<12>(s, at) else { return };
            let value = if u16_at(&e[2..]) == 3 { u16_at(&e[8..]) } else { u32_at(&e[8..]) };
            match (level, u16_at(&e)) {
                (0, 0x112) if (1..=8).contains(&value) => h.orientation = value as u8,
                (1, 0x201) => thumb = value as u64,
                (1, 0x202) => size = value as u64,
                _ => {}
            }
        }
        if thumb != 0 && size != 0 && tiff + thumb + size <= end {
            h.thumbnail = Some((tiff + thumb, size));
        }
        let Ok(next) = take::<4>(s, tiff + ifd + 2 + 12 * n) else { return };
        ifd = u32_at(&next) as u64;
    }
}

/// The preview the stock firmware appends to its photos: the file ends with 12 bytes, `....JRX.` and the preview's position,
/// big-endian (stock 0x02049bbc..0x02049c48).
pub(super) fn stock_preview(s: &mut dyn Source) -> Option<(u64, u64)> {
    let size = s.size();
    if size < 64 {
        return None;
    }
    let t: [u8; 12] = take(s, size - 12).ok()?;
    if &t[4..7] != b"JRX" {
        return None;
    }
    let at = u32::from_be_bytes([t[8], t[9], t[10], t[11]]) as u64;
    (at >= 2 && at < size - 14).then(|| (at, size - 12 - at))
}

/// An APP1 segment with Exif, into `out`; returns its length.
pub(super) fn exif_segment(out: &mut [u8], width: u32, height: u32, date: Option<&DateTime>) -> usize {
    const MAKE: &[u8] = b"Vision\0\0";
    const MODEL: &[u8] = b"Print Camera 211646\0";
    let mut date_text = *b"0000:00:00 00:00:00\0";
    if let Some(d) = date {
        let mut put = |at: usize, len: usize, mut v: u32| {
            for i in (0..len).rev() {
                date_text[at + i] = b'0' + (v % 10) as u8;
                v /= 10;
            }
        };
        put(0, 4, d.year as u32);
        put(5, 2, d.month as u32);
        put(8, 2, d.day as u32);
        put(11, 2, d.hour as u32);
        put(14, 2, d.minute as u32);
        put(17, 2, d.second as u32);
    }
    // TIFF starts at out[10]; IFD0, then the Exif IFD, then the texts.
    let (n0, n1) = if date.is_some() { (5u32, 4u32) } else { (4, 3) };
    let ifd1 = 8 + 2 + 12 * n0 + 4;
    let mut extra = ifd1 + 2 + 12 * n1 + 4;
    let tiff = &mut out[10..];
    tiff[..8].copy_from_slice(&[b'I', b'I', 42, 0, 8, 0, 0, 0]);
    let mut at = 8;
    let count = |tiff: &mut [u8], at: &mut usize, n: u32| {
        tiff[*at..*at + 2].copy_from_slice(&(n as u16).to_le_bytes());
        *at += 2;
    };
    fn entry(tiff: &mut [u8], at: &mut usize, tag: u16, kind: u16, n: u32, value: u32) {
        tiff[*at..*at + 2].copy_from_slice(&tag.to_le_bytes());
        tiff[*at + 2..*at + 4].copy_from_slice(&kind.to_le_bytes());
        tiff[*at + 4..*at + 8].copy_from_slice(&n.to_le_bytes());
        tiff[*at + 8..*at + 12].copy_from_slice(&value.to_le_bytes());
        *at += 12;
    }
    let mut text = |tiff: &mut [u8], at: &mut usize, tag: u16, s: &[u8]| {
        entry(tiff, at, tag, 2, s.len() as u32, extra);
        tiff[extra as usize..extra as usize + s.len()].copy_from_slice(s);
        extra += s.len() as u32;
    };
    count(tiff, &mut at, n0);
    text(tiff, &mut at, 0x10f, &MAKE[..7]);
    text(tiff, &mut at, 0x110, MODEL);
    entry(tiff, &mut at, 0x112, 3, 1, 1);
    if date.is_some() {
        text(tiff, &mut at, 0x132, &date_text);
    }
    entry(tiff, &mut at, 0x8769, 4, 1, ifd1);
    tiff[at..at + 4].fill(0);
    at += 4;
    count(tiff, &mut at, n1);
    entry(tiff, &mut at, 0x9000, 7, 4, u32::from_le_bytes(*b"0232"));
    if date.is_some() {
        text(tiff, &mut at, 0x9003, &date_text);
    }
    entry(tiff, &mut at, 0xa002, 4, 1, width);
    entry(tiff, &mut at, 0xa003, 4, 1, height);
    tiff[at..at + 4].fill(0);
    let len = 10 + extra as usize;
    out[..4].copy_from_slice(&[0xff, 0xe1, ((len - 2) >> 8) as u8, (len - 2) as u8]);
    out[4..10].copy_from_slice(b"Exif\0\0");
    len
}
