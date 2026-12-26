//! Unpacks a raw deflate stream (RFC 1951), bit by bit: small rather than fast, after zlib's `puff.c`. What comes out is checked by the
//! program's own checksum.

pub struct Input<F: FnMut() -> Option<u8>> {
    next: F,
    bits: u32,
    held: u32,
}

/// A code as its number of codes of each length and its symbols in order.
struct Code<const N: usize> {
    count: [u16; 16],
    symbol: [u16; N],
}

impl<const N: usize> Code<N> {
    fn new(lengths: &[u8]) -> Option<Self> {
        let mut code = Code { count: [0; 16], symbol: [0; N] };
        for &length in lengths {
            code.count[length as usize & 15] += 1;
        }
        let mut at = [0u16; 16];
        for length in 1..15 {
            at[length + 1] = at[length] + code.count[length];
        }
        for (symbol, &length) in lengths.iter().enumerate() {
            if length != 0 {
                let at = &mut at[length as usize & 15];
                *code.symbol.get_mut(*at as usize)? = symbol as u16;
                *at += 1;
            }
        }
        Some(code)
    }
}

const LENGTH_BASE: [u16; 29] =
    [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LENGTH_EXTRA: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DISTANCE_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289,
    16385, 24577,
];
const DISTANCE_EXTRA: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
const ORDER: [u8; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

impl<F: FnMut() -> Option<u8>> Input<F> {
    pub fn new(next: F) -> Self {
        Input { next, bits: 0, held: 0 }
    }

    fn take(&mut self, n: u32) -> Option<u32> {
        while self.held < n {
            self.bits |= ((self.next)()? as u32) << self.held;
            self.held += 8;
        }
        let value = self.bits & ((1 << n) - 1);
        self.bits >>= n;
        self.held -= n;
        Some(value)
    }

    fn symbol<const N: usize>(&mut self, code: &Code<N>) -> Option<u16> {
        let (mut read, mut first, mut index) = (0u32, 0u32, 0u32);
        for length in 1..16 {
            read |= self.take(1)?;
            let count = code.count[length] as u32;
            if read < first + count {
                return code.symbol.get((index + read - first) as usize).copied();
            }
            index += count;
            first = (first + count) << 1;
            read <<= 1;
        }
        None
    }

    /// Fills `out` exactly, or `None`.
    #[inline(never)]
    pub fn inflate(&mut self, out: &mut [u8]) -> Option<()> {
        let mut at = 0;
        loop {
            let last = self.take(1)? != 0;
            match self.take(2)? {
                0 => {
                    (self.bits, self.held) = (0, 0);
                    let length = self.take(16)?;
                    self.take(16)?;
                    for _ in 0..length {
                        *out.get_mut(at)? = self.take(8)? as u8;
                        at += 1;
                    }
                }
                kind @ (1 | 2) => {
                    let mut lengths = [0u8; 320];
                    let (literals, distances) = if kind == 1 {
                        for (i, l) in lengths.iter_mut().enumerate() {
                            *l = match i {
                                0..144 => 8,
                                144..256 => 9,
                                256..280 => 7,
                                280..288 => 8,
                                _ => 5,
                            };
                        }
                        (288, 30)
                    } else {
                        let literals = self.take(5)? as usize + 257;
                        let distances = self.take(5)? as usize + 1;
                        let mut meta = [0u8; 19];
                        for i in 0..self.take(4)? as usize + 4 {
                            meta[ORDER[i] as usize] = self.take(3)? as u8;
                        }
                        let meta = Code::<19>::new(&meta)?;
                        let mut i = 0;
                        while i < literals + distances {
                            let (value, times) = match self.symbol(&meta)? {
                                16 => (lengths[i.checked_sub(1)?], 3 + self.take(2)?),
                                17 => (0, 3 + self.take(3)?),
                                18 => (0, 11 + self.take(7)?),
                                length => (length as u8, 1),
                            };
                            for _ in 0..times {
                                *lengths.get_mut(i)? = value;
                                i += 1;
                            }
                        }
                        (literals, distances)
                    };
                    let literal = Code::<288>::new(lengths.get(..literals)?)?;
                    let distance = Code::<32>::new(lengths.get(literals..literals + distances)?)?;
                    loop {
                        let symbol = self.symbol(&literal)? as usize;
                        if symbol < 256 {
                            *out.get_mut(at)? = symbol as u8;
                            at += 1;
                        } else if symbol == 256 {
                            break;
                        } else {
                            let n = symbol - 257;
                            let length = *LENGTH_BASE.get(n)? as usize + self.take(*LENGTH_EXTRA.get(n)? as u32)? as usize;
                            let n = self.symbol(&distance)? as usize;
                            let back = *DISTANCE_BASE.get(n)? as usize + self.take(*DISTANCE_EXTRA.get(n)? as u32)? as usize;
                            let from = at.checked_sub(back)?;
                            if at + length > out.len() {
                                return None;
                            }
                            for i in 0..length {
                                out[at + i] = out[from + i];
                            }
                            at += length;
                            jt5295::watchdog::poll();
                        }
                    }
                }
                _ => return None,
            }
            if last {
                return (at == out.len()).then_some(());
            }
        }
    }
}
