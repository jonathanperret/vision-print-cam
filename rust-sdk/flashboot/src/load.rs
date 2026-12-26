//! The program, from the flash to its place in the RAM, a piece at each call of [`step`]: one is put in its place while the next arrives.
//! It lies in the flash as it is in a file (tools/vpc/src/program.rs), so the flash gives nothing but its bytes: no unpacking.
use jt5295::{flash::Flash, global::Global, println, time};

#[path = "../../launcher/kernel/src/elf.rs"]
mod elf;

/// Where the program's file is in the flash (tools/flash_image.py), and the end of its room: the settings and the album follow.
const PROGRAM_AT: u32 = 0x0e_3000;
const PROGRAM_END: u32 = 0x1f_8000;
/// Nothing of a program may be from here on: this program's pictures are (flashboot.ld).
const TOP: u32 = 0x0234_0000;

/// Large enough to keep coming while a picture of the face is drawn (some 20 ms): 14 ms at 18 MHz.
const CHUNK: usize = 0x8000;
#[repr(C, align(32))]
struct Chunks([[u32; CHUNK / 4]; 2]);
static mut CHUNKS: Chunks = Chunks([[0; CHUNK / 4]; 2]);
fn chunk(at: u32) -> *mut u8 {
    // SAFETY: only an address.
    unsafe { (&raw mut CHUNKS).cast::<u8>().add(at as usize & CHUNK) }
}

enum State {
    Coming,
    /// The memory after each piece's contents is being cleared: up to here.
    Clearing(u32),
    Over(Result<u32, &'static str>),
}
pub struct Loading {
    #[cfg_attr(feature = "from-ram", allow(dead_code))]
    flash: Option<Flash>,
    header: elf::Header,
    state: State,
    /// The place in the file of what is on its way, and the file's end once it is known.
    at: u32,
    end: u32,
    running: u32,
    /// At the stock firmware's speed: the first try was not whole.
    slow: bool,
}
static LOADING: Global<Loading> = Global::new(Loading { flash: None, header: elf::Header::EMPTY, state: State::Over(Err("not started")), at: 0, end: 0, running: 0, slow: false });

impl Loading {
    pub fn start() {
        LOADING.with(|l| {
            l.flash = Flash::open().ok();
            l.again()
        })
    }
    /// From the beginning.
    fn again(&mut self) {
        (self.at, self.end, self.header) = (0, PROGRAM_END - PROGRAM_AT, elf::Header::EMPTY);
        self.state = State::Coming;
        match &mut self.flash {
            Some(flash) => flash.fast(!self.slow),
            None => self.state = State::Over(Err("the flash does not answer")),
        }
        self.ask();
    }
    pub fn over() -> bool {
        LOADING.with(|l| matches!(l.state, State::Over(_)))
    }
    /// Where to enter the program, or what is wrong.
    pub fn result() -> Result<u32, &'static str> {
        LOADING.with(|l| match l.state {
            State::Over(result) => result,
            _ => Err("not loaded yet"),
        })
    }

    fn ask(&mut self) {
        #[cfg(not(feature = "from-ram"))]
        if let Some(flash) = &mut self.flash {
            // SAFETY: the chunk that is not being put in its place.
            if unsafe { flash.ask(PROGRAM_AT + self.at, chunk(self.at), CHUNK) }.is_err() {
                self.state = State::Over(Err("no read"));
            }
        }
    }
    fn arrived(&mut self) -> bool {
        #[cfg(not(feature = "from-ram"))]
        // SAFETY: as in `ask`.
        return self.flash.as_mut().is_some_and(|flash| unsafe { flash.arrived(chunk(self.at), CHUNK) });
        // What the flash would hold is in the RAM, put there by rehearsal.py.
        #[cfg(feature = "from-ram")]
        {
            const IN_RAM: u32 = 0x0227_0000;
            // SAFETY: a piece of this program's file, loaded by whoever started it.
            unsafe { core::ptr::copy_nonoverlapping((IN_RAM + self.at) as *const u8, chunk(self.at), CHUNK) };
            true
        }
    }

    fn step(&mut self) {
        match self.state {
            State::Coming => {
                if !self.arrived() {
                    return;
                }
                let here = self.at;
                if here == 0 {
                    // SAFETY: aligned, arrived, and nobody writes it now.
                    let first = unsafe { &*(chunk(0) as *const [u32; 128]) };
                    if self.header.read(first, self.end).is_err() || self.header.pieces.iter().any(|p| p.end > TOP) {
                        return self.fail("no program");
                    }
                    (self.end, self.running) = (self.header.pieces.iter().map(|p| p.to).max().unwrap_or(0), self.header.running);
                }
                self.at += CHUNK as u32;
                if self.at < self.end {
                    self.ask();
                }
                self.put(here);
                if self.at >= self.end && matches!(self.state, State::Coming) {
                    if !self.running != self.header.crc {
                        return self.fail("wrong checksum");
                    }
                    println!("FLASHBOOT: program loaded and checked, {} bytes, ticks {}", self.end, time::ticks());
                    self.state = State::Clearing(0);
                }
            }
            State::Clearing(from) => self.clear(from),
            State::Over(_) => {}
        }
    }
    fn fail(&mut self, why: &'static str) {
        println!("FLASHBOOT: {why}{}", if self.slow { "" } else { ": once more, slowly" });
        if self.slow {
            self.state = State::Over(Err(why));
        } else {
            self.slow = true;
            self.again();
        }
    }

    /// The chunk that begins at `here` in the file, to its place.
    fn put(&mut self, here: u32) {
        let mut running = self.running;
        for piece in &self.header.pieces {
            let (mut from, to) = (piece.from.max(here), piece.to.min(here + CHUNK as u32));
            // SAFETY: the piece's place is in the program's part of the RAM (checked: below TOP), and the bytes are the chunk's.
            unsafe {
                let source = |at: u32| chunk(here).add((at - here) as usize);
                let there = |at: u32| (piece.address + (at - piece.from)) as *mut u8;
                while from < to {
                    // a place in the file and its address are equal modulo 512 (elf.rs): whole words are whole in both
                    if from & 3 == 0 && to - from >= 4 {
                        let word = (source(from) as *const u32).read();
                        running = elf::crc_word(running, word);
                        (there(from) as *mut u32).write(word);
                        from += 4;
                    } else {
                        let byte = source(from).read();
                        running = elf::crc_byte(running ^ byte as u32);
                        there(from).write(byte);
                        from += 1;
                    }
                }
            }
        }
        self.running = running;
    }
    /// What a piece has beyond its contents is zero: 64 KB of it a call.
    fn clear(&mut self, from: u32) {
        let mut left = 0x1_0000;
        for piece in &self.header.pieces {
            let start = (piece.address + (piece.to - piece.from)).max(from);
            if start < piece.end {
                let length = (piece.end - start).min(left);
                // SAFETY: the piece's own memory, below TOP.
                unsafe { core::ptr::write_bytes(start as *mut u8, 0, length as usize) };
                left -= length;
                if left == 0 {
                    self.state = State::Clearing(start + length);
                    return;
                }
            }
        }
        self.state = State::Over(Ok(self.header.entry));
    }
}

/// Called at every wait.
pub fn step() {
    LOADING.with(Loading::step)
}
