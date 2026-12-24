//! Names: UTF-16 as the volumes keep them, upper case, short names (8.3).
use crate::Error;

pub const LONGEST: usize = 255;

#[derive(Clone)]
pub struct Name {
    pub units: [u16; LONGEST],
    pub len: usize,
}

impl Name {
    pub const EMPTY: Name = Name { units: [0; LONGEST], len: 0 };

    /// One part of a path. Spaces and dots at the end do not count, as everywhere on FAT.
    pub fn parse(text: &str) -> Result<Name, Error> {
        let mut name = Name::EMPTY;
        for unit in text.trim_end_matches([' ', '.']).encode_utf16() {
            if unit < 0x20 || unit < 0x80 && b"\"*/:<>?\\|\x7f".contains(&(unit as u8)) || name.len == LONGEST {
                return Err(Error::BadName);
            }
            name.push(unit);
        }
        if name.len == 0 { Err(Error::BadName) } else { Ok(name) }
    }
    pub fn units(&self) -> &[u16] {
        &self.units[..self.len]
    }
    pub fn push(&mut self, unit: u16) {
        if self.len < LONGEST {
            self.units[self.len] = unit;
            self.len += 1;
        }
    }
    pub fn chars(&self) -> impl Iterator<Item = char> + '_ {
        char::decode_utf16(self.units().iter().copied()).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
    }
    /// From a directory's short name; `case` has bit 3 for a base in small letters, bit 4 for such an extension.
    pub fn set_short(&mut self, short: &[u8], case: u8) {
        self.len = 0;
        for (part, small) in [(&short[..8], case & 8 != 0), (&short[8..11], case & 16 != 0)] {
            let length = part.iter().rposition(|&b| b != b' ').map_or(0, |i| i + 1);
            if self.len > 0 && length > 0 {
                self.push(b'.' as u16);
            }
            for (i, &b) in part[..length].iter().enumerate() {
                let b = if i == 0 && self.len == 0 && b == 5 { 0xe5 } else { b };
                self.push(match b {
                    0x80.. => CODE_PAGE_437.chars().nth(b as usize - 0x80).map_or(b'_' as u16, |c| c as u16),
                    _ if small => b.to_ascii_lowercase() as u16,
                    _ => b as u16,
                });
            }
        }
    }
}

/// The upper half of the PC's character set, which short names are in.
const CODE_PAGE_437: &str = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒáíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{a0}";

/// Upper case of the alphabets that have one, for volumes without their own table (FAT).
pub fn upper(c: u16) -> u16 {
    let odd = |c: u16| if c & 1 == 1 { c - 1 } else { c };
    let even = |c: u16| if c & 1 == 0 { c - 1 } else { c };
    match c {
        0x61..=0x7a => c - 32,
        0..=0xdf | 0xf7 => c,
        0xe0..=0xfe => c - 32,
        0xff => 0x178,
        0x130 | 0x131 | 0x138 | 0x149 | 0x178 | 0x17f => c,
        0x100..=0x137 | 0x14a..=0x177 | 0x1de..=0x1ef | 0x1f8..=0x21f | 0x222..=0x233 => odd(c),
        0x139..=0x148 | 0x179..=0x17e | 0x1cd..=0x1dc => even(c),
        0x3ac => 0x386,
        0x3ad..=0x3af => c - 37,
        0x3b1..=0x3c1 | 0x3c3..=0x3cb => c - 32,
        0x3cc => 0x38c,
        0x3cd | 0x3ce => c - 63,
        0x430..=0x44f => c - 32,
        0x450..=0x45f => c - 80,
        0x460..=0x481 | 0x48a..=0x4bf | 0x4d0..=0x52f | 0x1e00..=0x1e95 | 0x1ea0..=0x1eff => odd(c),
        0x4c1..=0x4ce => even(c),
        0x561..=0x586 => c - 48,
        0xff41..=0xff5a => c - 32,
        _ => c,
    }
}

/// A short name for a long one.
pub struct Short {
    pub bytes: [u8; 11],
    /// Bits 3 and 4, for a name kept without a long one.
    pub case: u8,
    /// It says the same as the long name, but for capitals.
    pub exact: bool,
    /// Capitals and small letters are mixed: exact or not, a long name is needed.
    pub mixed: bool,
}

impl Short {
    pub fn of(name: &Name) -> Short {
        let mut s = Short { bytes: [b' '; 11], case: 0, exact: true, mixed: false };
        let units = name.units();
        let start = units.iter().position(|&u| u != b'.' as u16 && u != b' ' as u16).unwrap_or(0);
        s.exact = start == 0;
        let units = &units[start..];
        let dot = units.iter().rposition(|&u| u == b'.' as u16);
        let (base, extension) = (&units[..dot.unwrap_or(units.len())], &units[dot.map_or(units.len(), |d| d + 1)..]);
        for (part, from, room, bit) in [(base, 0, 8, 8), (extension, 8, 3, 16)] {
            let (mut n, mut small, mut capital) = (0, false, false);
            for &u in part {
                let byte = match u {
                    0x20 | 0x2e => {
                        s.exact = false;
                        continue;
                    }
                    0x21..=0x7e if !b"+,;=[]".contains(&(u as u8)) => u as u8,
                    _ => {
                        s.exact = false;
                        b'_'
                    }
                };
                if n == room {
                    s.exact = false;
                    break;
                }
                small |= byte.is_ascii_lowercase();
                capital |= byte.is_ascii_uppercase();
                s.bytes[from + n] = byte.to_ascii_uppercase();
                n += 1;
            }
            s.mixed |= small && capital;
            if small {
                s.case |= bit;
            }
        }
        s
    }
    /// With `~n` at the end of the base, n one digit.
    pub fn numbered(&self, n: u8) -> [u8; 11] {
        let mut b = self.bytes;
        let length = b[..8].iter().position(|&c| c == b' ').unwrap_or(8).min(6);
        b[length] = b'~';
        b[length + 1] = b'0' + n;
        b[length + 2..8].fill(b' ');
        b
    }
    /// The same with four digits of `hash` in the base, once the first nine are taken.
    pub fn hashed(&self, hash: u16) -> Short {
        let mut bytes = self.bytes;
        let length = bytes[..8].iter().position(|&c| c == b' ').unwrap_or(8).min(2);
        bytes[length..8].fill(b' ');
        for i in 0..4 {
            bytes[length + i] = b"0123456789ABCDEF"[(hash >> (12 - 4 * i)) as usize & 15];
        }
        Short { bytes, case: 0, exact: false, mixed: self.mixed }
    }
}

/// Of a short name, in each part of the long one that belongs to it.
pub fn short_sum(short: &[u8]) -> u8 {
    short.iter().fold(0u8, |sum, &b| sum.rotate_right(1).wrapping_add(b))
}
/// exFAT's, of a name in upper case.
pub fn hash(units: &[u16]) -> u16 {
    units.iter().flat_map(|u| u.to_le_bytes()).fold(0u16, |h, b| h.rotate_right(1).wrapping_add(b as u16))
}
