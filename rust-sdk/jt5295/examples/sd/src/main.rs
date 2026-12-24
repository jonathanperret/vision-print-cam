//! Tries the card's driver, sectors only: the card's last 512 sectors are OVERWRITTEN with random runs of every alignment, compared with a copy in
//! RAM. Then it reads until the card is taken out, if `check.py` does so.
#![no_std]
#![no_main]
extern crate alloc;
use alloc::{format, vec, vec::Vec};
use jt5295::{console, end, global::Global, println, sd, service, spr, time};

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("PANIC: {info}");
    console::flush();
    loop {}
}

const SECTORS: usize = 512;
const PINS: [u32; 8] = [0x8344, 0x8100, 0x8080, 0x80c0, 0x8000, 0x8040, 0x9280, 0x8840];

/// What a program may do while the card is waited for, the card's functions included, which must refuse.
static MEANWHILE: Global<(u32, u32)> = Global::new((0, 0));
fn meanwhile() {
    // an empty write does nothing, so the queue is not emptied from here
    let refused = sd::write(0, &[]) == Err(sd::Error::Busy) && sd::sync() == Err(sd::Error::Busy) && sd::write(0, &[0; 512]) == Err(sd::Error::Busy) && sd::read(0, &mut [0; 512]) == Err(sd::Error::Busy) && sd::start() == Err(sd::Error::Busy);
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

/// `queue`: with writes that do not wait, through a queue of that many bytes.
fn random_runs(first: u32, runs: usize, queue: usize) {
    if queue != 0 {
        assert!(sd::write_behind(Some(vec![0u8; queue].leak())).unwrap().is_none());
    }
    let mut copy = vec![0u8; SECTORS * 512];
    sd::read(first, &mut copy).unwrap();
    println!("before: {:08x}", crc(&copy));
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
        let left = sd::behind();
        let given = sd::write_behind(None).unwrap().unwrap();
        assert!(given.len() == queue && sd::behind() == 0);
        println!("queue of {queue} bytes: {left} left at the end");
        drop(unsafe { alloc::boxed::Box::from_raw(given) });
    }
    sd::sync().unwrap();
    let mut whole = vec![0u8; SECTORS * 512];
    sd::read(first, &mut whole).unwrap();
    assert!(whole == copy, "the whole at the end");
    println!("after: {:08x}", crc(&copy));
}

/// 230 KB a second for two seconds, as a film, by a program that serves the drivers every 10 ms only: how long the writes take it.
fn film(first: u32) {
    let picture = vec![0x5au8; 23 * 512];
    sd::write_behind(Some(vec![0u8; 256 << 10].leak())).unwrap();
    let start = time::ticks();
    let (mut longest, mut most, mut longest_poll) = (0, 0, 0);
    for n in 0..40u32 {
        while time::ticks() - start < n * time::HZ / 20 {
            let t = time::ticks();
            while time::ticks() - t < time::HZ / 100 {}
            let t = time::ticks();
            service::poll();
            longest_poll = longest_poll.max(time::ticks() - t);
        }
        let t = time::ticks();
        sd::write(first + n * 23 % 480, &picture).unwrap();
        longest = longest.max(time::ticks() - t);
        most = most.max(sd::behind());
    }
    let ms = |t: u32| t * 1000 / time::HZ;
    println!("film: the longest write {} ms, the longest poll {} ms, at most {most} bytes waiting, {} at the end", ms(longest), ms(longest_poll), sd::behind());
    sd::write_behind(None).unwrap();
    sd::sync().unwrap();
    let mut whole = vec![0u8; SECTORS * 512];
    sd::read(first, &mut whole).unwrap();
    assert!((0..40).all(|n| whole[n * 23 % 480 * 512..][..picture.len()] == picture));
    println!("after: {:08x}", crc(&whole));
}

fn speed(first: u32) {
    let mut buffer = vec![0u8; 64 * 512 + 16];
    let aligned = buffer.as_ptr().align_offset(16);
    for (what, shift) in [("aligned", aligned), ("unaligned", aligned + 1)] {
        for count in [1, 8, 64] {
            let mut us = [0; 2];
            for (write, us) in us.iter_mut().enumerate() {
                let start = time::ticks();
                for n in (0..256).step_by(count) {
                    let part = &mut buffer[shift..shift + count * 512];
                    if write == 1 { sd::write(first + n, part) } else { sd::read(first + n, part) }.unwrap();
                }
                *us = (time::ticks() - start) * 1000 / 32768 * 1000 / 256;
            }
            println!("{what}, {count} sectors at a time: {} us per sector read, {} written", us[0], us[1]);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    console::init();
    service::on_poll(meanwhile);
    let before = PINS.map(spr::read);
    assert_eq!(sd::read(0, &mut [0; 512]), Err(sd::Error::NoCard));
    let sectors = match sd::start() {
        Ok(n) => n,
        Err(e) => {
            println!("sd: {e:?}");
            assert_eq!(sd::sectors(), 0);
            console::flush();
            end::to_loader();
            return 0;
        }
    };
    println!("sd: {sectors} sectors, protected: {}", sd::write_protected());
    let mut two: Vec<u8> = vec![0; 1024];
    assert_eq!(sd::read(sectors, &mut two), Err(sd::Error::Range));
    assert_eq!(sd::read(sectors - 1, &mut two), Err(sd::Error::Range));
    assert_eq!(sd::write(sectors - 1, &two), Err(sd::Error::Range));
    assert_eq!(sd::write(0, &two[..1000]), Err(sd::Error::Range));
    assert_eq!(sd::read(5, &mut []), Ok(()));
    let last = sectors - SECTORS as u32;
    random_runs(last, 300, 0);
    random_runs(last, 300, 64 << 10);
    random_runs(last, 200, 3000);
    film(last);
    speed(0);
    let (calls, inside) = MEANWHILE.get();
    println!("meanwhile: {calls} calls, {inside} while the card was busy");
    println!("sd: {}", format!("{:?}", sd::start()));
    println!("sd: done");
    console::flush();
    let start = time::ticks();
    while time::ticks() - start < 3 * time::HZ {
        if let Err(e) = sd::read(7, &mut two) {
            println!("removed: {e:?}, {} sectors; then {:?}, {:?}, {:?}", sd::sectors(), sd::read(7, &mut two), sd::sync(), sd::start());
            break;
        }
    }
    sd::stop();
    println!("pins as before: {}", before == PINS.map(spr::read));
    end::to_loader();
    0
}
