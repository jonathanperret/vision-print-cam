//! Fixed-point helpers. Angles: 65536 to the turn, 0 = north (+z), clockwise. Sines: 16384 = 1. Lengths in the simulation: 1/65536 m;
//! in the renderer: 1/256 m.
use crate::trig::SIN;

pub const ONE: i32 = 1 << 16;

/// Metres (or m/s, ...) to 1/65536, at compile time.
pub const fn q(v: f64) -> i32 {
    (v * 65536.0) as i32
}
#[inline]
pub fn mul(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64) >> 16) as i32
}
pub fn div(a: i32, b: i32) -> i32 {
    (((a as i64) << 16) / b as i64) as i32
}
pub fn sin(a: i32) -> i32 {
    let a = a & 0xffff;
    let (quarter, rest) = (a >> 14, a & 0x3fff);
    let at = |r: i32| {
        let i = (r >> 6) as usize;
        let (s0, s1) = (SIN[i] as i32, SIN[(i + 1).min(256)] as i32);
        s0 + (((s1 - s0) * (r & 63)) >> 6)
    };
    match quarter {
        0 => at(rest),
        1 => at(0x4000 - rest),
        2 => -at(rest),
        _ => -at(0x4000 - rest),
    }
}
pub fn cos(a: i32) -> i32 {
    sin(a + 0x4000)
}
/// The heading of the vector (x, z).
pub fn heading(x: i32, z: i32) -> i32 {
    if x == 0 && z == 0 {
        return 0;
    }
    let (ax, az) = (x.unsigned_abs() as u64, z.unsigned_abs() as u64);
    let (lo, hi) = (ax.min(az), ax.max(az));
    let t = ((lo << 14) / hi) as i64; // 0..16384
    // atan t = t (pi / 4 + 0.273 (1 - t)) rad within 0.004, in 65536ths of a turn
    let mut a = ((t * (8192 + ((2847 * (16384 - t)) >> 14))) >> 14) as i32;
    if ax > az {
        a = 0x4000 - a;
    }
    if z < 0 {
        a = 0x8000 - a;
    }
    if x < 0 {
        a = -a;
    }
    a & 0xffff
}
/// An angle difference as -32768..32767.
#[inline]
pub fn wrap(a: i32) -> i32 {
    a as i16 as i32
}
pub fn sqrt(v: u64) -> u32 {
    let mut bit = 1u64 << ((63 - (v | 1).leading_zeros()) & !1);
    let (mut n, mut r) = (v, 0u64);
    while bit != 0 {
        if n >= r + bit {
            n -= r + bit;
            r = (r >> 1) + bit;
        } else {
            r >>= 1;
        }
        bit >>= 2;
    }
    r as u32
}
pub fn hypot(x: i32, z: i32) -> i32 {
    sqrt((x as i64 * x as i64 + z as i64 * z as i64) as u64) as i32
}

pub struct Rng(pub u32);
impl Rng {
    pub fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
    pub fn below(&mut self, n: u32) -> u32 {
        ((self.next() >> 16) * n) >> 16
    }
}
