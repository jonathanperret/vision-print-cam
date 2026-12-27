//! Tries the chip's drivers alone (`jt5295`, as `apx::hw`), harder than a program does: the memory routines and the heap, the screen, the speaker, the card's
//! sectors. No keys; it ends by itself. `run_emu_checks.sh` looks at what it plays and at what it leaves on the card.
//!
//! **The card's last 512 sectors are overwritten.** For the emulator.
#![no_std]
#![no_main]
extern crate alloc;
use alloc::{boxed::Box, vec, vec::Vec};
use apx::{
    card::{Card, CardError, Mode},
    hw::{
        audio::{
            self,
            speaker::{self, Error},
        },
        console, end,
        global::Global,
        lcd::{self, Order, State},
        sd, service, spr, time,
    },
    println,
};

/// Copies of every alignment, and a heap whose blocks come and go.
fn memory() {
    let source: Vec<u8> = (0..200).map(|i| i as u8 ^ 0x5a).collect();
    for from in 0..5 {
        for to in 0..5 {
            for length in [0, 1, 3, 4, 17, 64, 150] {
                let mut out = [0xeeu8; 200];
                out[to..to + length].copy_from_slice(&source[from..from + length]);
                assert!(out.iter().enumerate().all(|(i, &b)| b == if (to..to + length).contains(&i) { source[i - to + from] } else { 0xee }));
            }
        }
    }
    let mut kept: Vec<Vec<u8>> = Vec::new();
    for i in 1..400usize {
        kept.push(vec![i as u8; i * 7 % 300]);
        if i % 3 == 0 {
            kept.swap_remove(i * 31 % kept.len());
        }
    }
    assert!(kept.iter().all(|v| v.iter().all(|&b| b == v[0])));
    println!("drivers: memory good");
}

const PITCH: usize = 320;
#[repr(C, align(32))]
struct Planes {
    luma: [u8; PITCH * 320],
    chroma: [u8; PITCH * 160],
}
static PLANES: Global<Planes> = Global::new(Planes { luma: [0; PITCH * 320], chroma: [128; PITCH * 160] });

/// Dark on the left to light on the right, and a white square in the first corner.
fn draw(width: usize, height: usize) {
    PLANES.with(|p| {
        for y in 0..height {
            for x in 0..width {
                p.luma[y * PITCH + x] = if x < 24 && y < 24 { 255 } else { (x * 200 / width) as u8 };
            }
        }
    });
}
fn send(x: u32, y: u32, width: u32, height: u32) {
    let (luma, chroma) = PLANES.with(|p| (p.luma.as_ptr(), p.chroma.as_ptr()));
    // SAFETY: the planes are written by `draw` only, and nothing is being sent then.
    unsafe {
        assert!(lcd::send(x, y, width, height, luma, chroma, PITCH as u32));
        assert!(!lcd::send(x, y, width, height, luma, chroma, PITCH as u32), "taken while busy");
    }
    while lcd::state() == State::Busy {
        service::poll();
    }
    assert!(lcd::state() == State::Ready);
}
/// Both orders, a part of the screen, the TE line, and a second start.
fn screen() {
    assert!(lcd::start());
    draw(320, 240);
    send(0, 0, 320, 240);
    send(100, 60, 64, 32);
    assert!(lcd::set_order(Order::Panel) && lcd::set_te_sync(true));
    draw(240, 320);
    for _ in 0..3 {
        send(0, 0, 240, 320);
    }
    assert!(lcd::start(), "started again");
    let bad = Box::new([0u8; 8]);
    // SAFETY: refused, as the chroma is at an odd address.
    assert!(!unsafe { lcd::send(0, 0, 320, 240, bad.as_ptr(), bad.as_ptr().wrapping_add(1), 320) });
    assert!(lcd::set_order(Order::Landscape));
    draw(320, 240);
    send(0, 0, 320, 240);
    println!("drivers: screen good: {} pictures, {} timeouts", lcd::transfers(), lcd::timeouts());
}

const BLOCK: usize = 512;
#[repr(C, align(32))]
struct Blocks([[i16; BLOCK]; 2]);
static mut BLOCKS: Blocks = Blocks([[0; BLOCK]; 2]);

/// Block `n` of the two, with a ramp that goes on from `from`: 1 to 1000, again and again.
fn ramp(n: usize, from: &mut i16) -> *const [i16] {
    // SAFETY: the callers fill a block only when it is not being played.
    let b = unsafe { &mut (*&raw mut BLOCKS).0[n] };
    for s in b.iter_mut() {
        *from = *from % 1000 + 1;
        *s = *from;
    }
    b
}
/// A block at each rate, then [`STREAM`] blocks without a gap, then what happens when there is none left.
const STREAM: usize = 16;
fn sound() {
    audio::start().unwrap();
    for rate in [16_000, 8_000, 32_000] {
        let mut v = 0;
        // SAFETY (here and below): a block is not written before it has been played.
        unsafe { speaker::play(ramp(0, &mut v), rate) }.unwrap();
        assert_eq!(unsafe { speaker::play(ramp(1, &mut v), rate) }, Err(Error::Busy));
        while speaker::busy() {
            service::poll();
        }
        time::delay_ms(20);
    }
    let mut v = 0;
    unsafe { speaker::play(ramp(0, &mut v), 16_000) }.unwrap();
    for n in 1..STREAM {
        let block = ramp(n % 2, &mut v);
        while !speaker::ready() {
            service::poll();
        }
        unsafe { speaker::queue(block) }.unwrap();
        assert_eq!(unsafe { speaker::queue(block) }, Err(Error::Busy));
        while !speaker::ready() {
            service::poll();
        }
    }
    while speaker::playing() {
        service::poll();
    }
    assert_eq!(unsafe { speaker::queue(ramp(0, &mut v)) }, Err(Error::Dry));
    speaker::stop();
    audio::stop();
    println!("drivers: speaker good");
}

const SECTORS: usize = 512;

/// What a program may do while the card is waited for, the card's functions included, which must refuse.
static MEANWHILE: Global<(u32, u32)> = Global::new((0, 0));
fn meanwhile() {
    // an empty write does nothing, so the queue is not emptied from here
    let busy = Err(sd::Error::Busy);
    let refused = sd::write(0, &[]) == busy
        && sd::sync() == busy
        && sd::write(0, &[0; 512]) == busy
        && sd::read(0, &mut [0; 512]) == busy
        && sd::start() == Err(sd::Error::Busy);
    let (calls, inside) = MEANWHILE.get();
    MEANWHILE.set((calls + 1, inside + refused as u32));
}

struct Random(u32);
impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 4) as usize % n
    }
}
fn crc(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |crc, b| (0..8).fold(crc ^ *b as u32, |c, _| c >> 1 ^ if c & 1 != 0 { 0xedb8_8320 } else { 0 }))
}

/// Reads and writes of random lengths and alignments, compared with a copy in RAM. `queue`: with writes that do not wait, through a queue of that many bytes.
fn random_runs(first: u32, runs: usize, queue: usize) {
    if queue != 0 {
        assert!(sd::write_behind(Some(vec![0u8; queue].leak())).unwrap().is_none());
    }
    let mut copy = vec![0u8; SECTORS * 512];
    sd::read(first, &mut copy).unwrap();
    let mut random = Random(0x1234_5679 + queue as u32);
    let mut buffer = vec![0u8; 24 * 512 + 64];
    let (mut at, mut last_was_read) = (0, false);
    for run in 0..runs {
        // Half of them go on where the last one stopped.
        let most = if random.below(3) == 0 { 23 } else { 3 };
        let count = 1 + random.below(most);
        if random.below(2) == 0 || at + count > SECTORS {
            at = random.below(SECTORS - count + 1);
        }
        if random.below(4) != 0 {
            last_was_read = random.below(2) == 0;
        }
        let shift = if random.below(2) == 0 { buffer.as_ptr().align_offset(16) } else { random.below(33) };
        let (from, to) = (at * 512, (at + count) * 512);
        if last_was_read {
            buffer.fill(0xa5);
            sd::read(first + at as u32, &mut buffer[shift..shift + count * 512]).unwrap_or_else(|e| panic!("run {run}: read {e:?}"));
            assert!(buffer[shift..shift + count * 512] == copy[from..to], "run {run}: {count} sectors read at {at}, shift {shift}");
            assert!(buffer[..shift].iter().chain(&buffer[shift + count * 512..]).all(|b| *b == 0xa5), "run {run}: around the buffer");
        } else {
            for b in &mut buffer[shift..shift + count * 512] {
                *b = random.below(256) as u8;
            }
            copy[from..to].copy_from_slice(&buffer[shift..shift + count * 512]);
            sd::write(first + at as u32, &buffer[shift..shift + count * 512]).unwrap_or_else(|e| panic!("run {run}: write {e:?}"));
        }
        at += count;
        match random.below(12) {
            0 => sd::sync().unwrap(),
            1 => time::delay_ms(60), // a writing left open is ended meanwhile
            _ => {}
        }
    }
    if queue != 0 {
        let given = sd::write_behind(None).unwrap().unwrap();
        assert!(given.len() == queue && sd::behind() == 0);
        // SAFETY: the vector leaked above.
        drop(unsafe { Box::from_raw(given) });
    }
    sd::sync().unwrap();
    let mut whole = vec![0u8; SECTORS * 512];
    sd::read(first, &mut whole).unwrap();
    assert!(whole == copy, "the whole at the end");
    println!("drivers: sectors {:08x}", crc(&copy));
}

fn card() {
    // The registers of the pins and of the clocks the card shares with others: as they were, at the end.
    const PINS: [u32; 8] = [0x8344, 0x8100, 0x8080, 0x80c0, 0x8000, 0x8040, 0x9280, 0x8840];
    let before = PINS.map(spr::read);
    service::on_poll(meanwhile);
    assert_eq!(sd::read(0, &mut [0; 512]), Err(sd::Error::NoCard), "before the start");
    let sectors = sd::start().unwrap();
    let mut two = vec![0; 1024];
    assert_eq!(sd::read(sectors, &mut two), Err(sd::Error::Range));
    assert_eq!(sd::read(sectors - 1, &mut two), Err(sd::Error::Range));
    assert_eq!(sd::write(sectors - 1, &two), Err(sd::Error::Range));
    assert_eq!(sd::write(0, &two[..1000]), Err(sd::Error::Range));
    assert_eq!(sd::read(5, &mut []), Ok(()));
    let last = sectors - SECTORS as u32;
    random_runs(last, 200, 0);
    random_runs(last, 200, 64 << 10);
    random_runs(last, 100, 3000);
    assert!(MEANWHILE.get().1 > 0, "never served while the card was busy");
    println!("drivers: card good");
    // The card is taken out about now, in one of the sessions.
    let start = time::ticks();
    while time::ticks().wrapping_sub(start) < 2 * time::HZ {
        if let Err(e) = sd::read(7, &mut two) {
            println!("drivers: taken out: {e:?}, {} sectors; then {:?}, {:?}, {:?}", sd::sectors(), sd::read(7, &mut two), sd::sync(), sd::start());
            break;
        }
    }
    sd::stop();
    assert!(before == PINS.map(spr::read), "the pins as before");
}

/// A file still open when the program ends: the end closes it.
fn left_open() -> Result<(), CardError> {
    let card = Card::mount()?;
    let mut file = card.open_with("/OPEN.TXT", Mode::CreateNew)?;
    file.write(b"written before the end")?;
    core::mem::forget(file);
    core::mem::forget(card);
    Ok(())
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    console::init();
    memory();
    screen();
    sound();
    card();
    println!("drivers: file left open: {:?}", left_open());
    println!("drivers: done");
    console::flush();
    end::to_loader();
    0
}
