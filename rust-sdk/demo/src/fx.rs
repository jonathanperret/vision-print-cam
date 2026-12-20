//! Integer maths: sine and cosine from a table, a random number generator.
include!(concat!(env!("OUT_DIR"), "/sin.rs"));

/// A full turn in angle units.
pub const TURN: u32 = 65_536;

/// sin of `a` (65536 = full turn), in Q14 (16384 = 1.0).
pub fn sin(a: u32) -> i32 {
    SIN[((a >> 6) & 1023) as usize] as i32
}
pub fn cos(a: u32) -> i32 {
    sin(a.wrapping_add(TURN / 4))
}

/// xorshift32.
pub struct Rng(u32);

impl Rng {
    pub const fn new(seed: u32) -> Self {
        Rng(if seed == 0 { 0x9e37_79b9 } else { seed })
    }
    pub fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    /// 0..n
    pub fn below(&mut self, n: u32) -> u32 {
        ((self.next() as u64 * n as u64) >> 32) as u32
    }
    /// lo..=hi
    pub fn range(&mut self, lo: i32, hi: i32) -> i32 {
        lo + self.below((hi - lo + 1) as u32) as i32
    }
}
