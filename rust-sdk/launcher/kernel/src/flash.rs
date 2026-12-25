//! The camera application as the flash holds it (tools/flash_image.py): read, unpacked and put in its place, as the starter does at power-on
//! (../../../flashboot), which this never enters. The registers are those of ../../../jt5295/src/flash.rs, at the same 6 MHz, but the CPU unpacks
//! 4 KB while the next 4 KB arrive. In the loader's place (../kernel.ld).
use crate::{WORK, api::Error, app::Program};
use jt5295::{cache, spr::fixed, time, watchdog};

/// "PACK", the length packed, the length unpacked, a raw deflate stream (RFC 1951).
const PROGRAM_AT: u32 = 0x08_3000;
/// Nothing past the starter's own limit is read, but for the sector after it, which the last bits may lie against.
const PROGRAM_END: u32 = 0x0e_4000;
/// Where its file is unpacked, as by the starter: nothing of a program that goes in the flash is from here on (flash_image.py).
pub const BUFFER: u32 = 0x0228_0000;
const FILE_MOST: u32 = 0x10_0000;
/// Two halves by turns.
const CHUNKS: u32 = WORK + 0x6000;
const CHUNK: u32 = 4096;

const CONTROL: u32 = 0x9000;
const DMA: u32 = 0x900c;
const START: u32 = 0x9244;
const DONE: u32 = 0x9248;
const DATA: u32 = 0x9250;
const RECEIVE: u32 = 0x80;
const DESELECT: u32 = 0x4000;

#[inline(always)]
fn swap<const REGISTER: u32>(mask: u32, value: u32) -> u32 {
    let before = fixed::read::<REGISTER>();
    fixed::write::<REGISTER>(before & !mask | value & mask);
    before
}
/// The registers that are not the controller's own; what they were.
#[inline(never)]
fn shared(v: &[u32; 7]) -> [u32; 7] {
    [
        swap::<0x8850>(0xf000_0000, v[0]),
        swap::<0x8844>(8, v[1]),
        swap::<0x8840>(1 << 20, v[2]),
        swap::<0x8344>(3 << 20, v[3]),
        swap::<0x8100>(0xd00, v[4]),
        swap::<0x8040>(0xd00, v[5]),
        swap::<0x8000>(0x400, v[6]),
    ]
}
fn set_up() {
    fixed::write::<CONTROL>(0x0111_5005);
    fixed::write::<0x9004>(0);
    fixed::write::<0x9008>(0);
    fixed::write::<DMA>(0);
    fixed::write::<START>(0x03ff_0000);
    fixed::write::<DONE>(0);
    fixed::write::<0x924c>(36_000_000 / 6_000_000 - 1);
    fixed::write::<DATA>(0);
    fixed::write::<0x9254>(0);
    fixed::write::<0x9258>(0);
    fixed::write::<0x925c>(0);
    fixed::write::<0x9260>(0xffff);
    fixed::write::<0x9264>(!0);
    fixed::write::<0x9268>(0);
    fixed::write::<0x9270>(0x0fff_ffff);
    fixed::write::<0x926c>(0x0fff_ffff);
    fixed::write::<0x9274>(0);
    fixed::write::<0x9278>(0);
    fixed::write::<0x927c>(0);
}
fn wait(flag: u32, ticks: u32) -> bool {
    time::wait_while(ticks, || fixed::read::<DONE>() & flag == 0)
}

/// The packed stream, bit by bit.
struct Input {
    bits: u32,
    held: u32,
    /// The next byte, and the end of its chunk.
    from: *const u8,
    end: *const u8,
    /// The flash address of the chunk that is on its way.
    at: u32,
    bad: bool,
}

impl Input {
    /// Asks for the chunk at `self.at`; it arrives by itself.
    fn ask(&mut self) {
        if self.at >= PROGRAM_END {
            self.bad = true;
            return;
        }
        fixed::clear::<CONTROL>(DESELECT);
        for byte in [3, self.at >> 16, self.at >> 8, self.at] {
            fixed::clear::<CONTROL>(RECEIVE);
            fixed::write::<DATA>(byte & 0xff);
            fixed::write::<START>(1);
            self.bad |= !wait(1, 164);
        }
        let to = CHUNKS + (self.at & CHUNK);
        cache::invalidate(to, CHUNK as usize);
        fixed::set::<CONTROL>(2);
        fixed::set::<DMA>(0x85);
        fixed::write::<0x9254>(CHUNK / 4 - 1);
        fixed::write::<0x9258>(to);
        fixed::write::<0x925c>(0x0600_0000);
        fixed::write::<START>(0x2_0000);
        fixed::write::<START>(2);
    }
    /// Waits for it, asks for the one after, and goes on in it.
    #[inline(never)]
    fn next(&mut self) {
        watchdog::poll();
        self.finish();
        let there = CHUNKS + (self.at & CHUNK);
        cache::invalidate(there, CHUNK as usize);
        self.from = there as *const u8;
        self.end = (there + CHUNK) as *const u8;
        self.at += CHUNK;
        self.ask();
    }
    fn finish(&mut self) {
        self.bad |= !wait(2, time::ms(100));
        fixed::clear::<CONTROL>(2);
        fixed::clear::<DMA>(0xc_00ff);
        fixed::set::<CONTROL>(DESELECT);
    }
    /// At least 25 bits held.
    #[inline(always)]
    fn fill(&mut self) {
        while self.held <= 24 {
            if self.from == self.end {
                self.next();
            }
            // SAFETY: inside the chunk.
            unsafe {
                self.bits |= (self.from.read() as u32) << self.held;
                self.from = self.from.add(1);
            }
            self.held += 8;
        }
    }
    #[inline(always)]
    fn drop(&mut self, n: u32) {
        self.bits >>= n;
        self.held -= n;
    }
    fn take(&mut self, n: u32) -> u32 {
        self.fill();
        let value = self.bits & ((1 << n) - 1);
        self.drop(n);
        value
    }
    /// A symbol of `code`, or a number that is none.
    #[inline(always)]
    fn symbol(&mut self, code: &Code) -> u32 {
        self.fill();
        // SAFETY: ten bits.
        let entry = unsafe { *code.quick.get_unchecked((self.bits & 1023) as usize) } as u32;
        if entry != 0 {
            self.drop(entry & 15);
            return entry >> 4;
        }
        self.long(code)
    }
    #[inline(never)]
    fn long(&mut self, code: &Code) -> u32 {
        let (mut read, mut first, mut index) = (0, 0, 0);
        for &count in &code.count[1..] {
            read |= self.bits & 1;
            self.drop(1);
            let count = count as u32;
            if read < first + count {
                return code.symbol.get((index + read - first) as usize).map_or(!0, |&s| s as u32);
            }
            index += count;
            first = (first + count) << 1;
            read <<= 1;
        }
        !0
    }
}

/// A Huffman code: how many symbols of each length, the symbols in order, and what ten bits begin with (symbol and length; 0: a longer one).
struct Code {
    count: [u16; 16],
    symbol: [u16; 288],
    quick: [u16; 1024],
}

impl Code {
    /// For `n` symbols of these lengths, 15 at most.
    #[inline(never)]
    fn set(&mut self, lengths: *const u8, n: usize) {
        // SAFETY: numbers.
        unsafe { core::ptr::write_bytes(self, 0, 1) };
        let (mut code, mut index) = (0u32, 0);
        for length in 1..16u32 {
            code <<= 1;
            for symbol in 0..n {
                // SAFETY: as the caller says; the writes to `quick` are masked.
                if unsafe { *lengths.add(symbol) } as u32 != length {
                    continue;
                }
                if let Some(count) = self.count.get_mut(length as usize) {
                    *count += 1;
                }
                if let Some(place) = self.symbol.get_mut(index) {
                    *place = symbol as u16;
                }
                index += 1;
                let mut at = code.reverse_bits() >> (32 - length);
                while length <= 10 && at < 1024 {
                    unsafe { *self.quick.get_unchecked_mut(at as usize) = (symbol as u16) << 4 | length as u16 };
                    at += 1 << length;
                }
                code += 1;
            }
        }
    }
}

const ORDER: [u8; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

/// `None`: the stream contradicts itself, or does not give `end - out` bytes.
#[inline(never)]
fn inflate(input: &mut Input, mut out: *mut u8, end: *mut u8) -> Option<()> {
    // SAFETY: numbers. (A constant would lie in the kernel, 1.6 KB of zeros.)
    let (mut literal, mut distance): (Code, Code) = unsafe { (core::mem::zeroed(), core::mem::zeroed()) };
    let start = out;
    loop {
        // (a flash that stops answering gives no more than the block that is being read)
        if input.bad {
            return None;
        }
        let last = input.take(1) != 0;
        // 288 + 32, and what the last repeat may write past them
        let mut lengths = [0u8; 320 + 138];
        match input.take(2) {
            0 => {
                input.drop(input.held & 7);
                let length = input.take(16) as usize;
                input.take(16);
                if length > end as usize - out as usize {
                    return None;
                }
                for _ in 0..length {
                    // SAFETY: below `end`, here and in what follows.
                    unsafe {
                        out.write(input.take(8) as u8);
                        out = out.add(1);
                    }
                }
                if last { break } else { continue }
            }
            1 => {
                for (symbol, length) in lengths.iter_mut().enumerate() {
                    *length = match symbol {
                        0..144 => 8,
                        144..256 => 9,
                        256..280 => 7,
                        280..288 => 8,
                        _ => 5,
                    };
                }
                literal.set(lengths.as_ptr(), 288);
                distance.set(&raw const lengths[288], 30);
            }
            2 => {
                let literals = input.take(5) as usize + 257;
                let distances = input.take(5) as usize + 1;
                let mut meta = [0u8; 32];
                for &symbol in ORDER.iter().take(input.take(4) as usize + 4) {
                    meta[(symbol & 31) as usize] = input.take(3) as u8;
                }
                distance.set(meta.as_ptr(), 19);
                let mut n = 0;
                while n < literals + distances {
                    let symbol = input.symbol(&distance);
                    let (value, times) = match symbol {
                        0..16 => (symbol as u8, 1),
                        16 => (*lengths.get(n.wrapping_sub(1))?, 3 + input.take(2)),
                        17 => (0, 3 + input.take(3)),
                        18 => (0, 11 + input.take(7)),
                        _ => return None,
                    };
                    for _ in 0..times {
                        *lengths.get_mut(n)? = value;
                        n += 1;
                    }
                }
                literal.set(lengths.as_ptr(), literals);
                distance.set(lengths.as_ptr().wrapping_add(literals), distances);
            }
            _ => return None,
        }
        loop {
            let symbol = input.symbol(&literal);
            if symbol < 256 {
                if out == end {
                    return None;
                }
                unsafe {
                    out.write(symbol as u8);
                    out = out.add(1);
                }
                continue;
            }
            if symbol == 256 {
                break;
            }
            // the lengths and the distances of the RFC's tables, computed: after the first few, groups of four and of two, each with one bit more
            let n = symbol - 257;
            let length = match n {
                0..8 => 3 + n,
                8..28 => {
                    let extra = n / 4 - 1;
                    3 + ((4 + n % 4) << extra) + input.take(extra)
                }
                28 => 258,
                _ => return None,
            } as usize;
            let n = input.symbol(&distance);
            let back = match n {
                0..4 => 1 + n,
                4..30 => {
                    let extra = n / 2 - 1;
                    1 + ((2 + n % 2) << extra) + input.take(extra)
                }
                _ => return None,
            } as usize;
            if back > out as usize - start as usize || length > end as usize - out as usize {
                return None;
            }
            for _ in 0..length {
                unsafe {
                    out.write(out.sub(back).read());
                    out = out.add(1);
                }
            }
        }
        if last {
            break;
        }
    }
    (out == end).then_some(())
}

/// The application in its place, checked; `program` then has its entry. Everything in the RAM but the kernel and its stack is written over.
#[inline(never)]
pub fn load(program: &mut Program) -> Result<(), Error> {
    let before = shared(&[0x3000_0000, 0, 0, 1 << 20, 0xd00, 0, 0x400]);
    set_up();
    let mut input = Input { bits: 0, held: 0, from: core::ptr::null(), end: core::ptr::null(), at: PROGRAM_AT, bad: false };
    input.ask();
    input.next();
    let head = input.from as *const [u32; 3];
    // SAFETY: the start of the first chunk.
    let [magic, _, size] = unsafe { head.read() };
    let good = magic == u32::from_le_bytes(*b"PACK") && (512..=FILE_MOST).contains(&size) && {
        input.from = input.from.wrapping_add(12);
        inflate(&mut input, BUFFER as *mut u8, (BUFFER + size) as *mut u8).is_some()
    };
    input.finish();
    fixed::clear::<CONTROL>(1);
    shared(&before);
    if !good || input.bad {
        return Err(Error::Damaged);
    }
    program.from_memory(BUFFER as *const u8, size, BUFFER, watchdog::poll)
}
