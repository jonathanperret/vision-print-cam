//! The card's files: apx's card.rs in the emulator (`--sd IMAGE --sd-out FILE`). A card without a volume is formatted, any other gets a folder TEST.
//! check.py runs it on several cards and has what it leaves on them checked.
#![no_std]
#![no_main]
extern crate alloc;
use alloc::{format, string::String, vec, vec::Vec};
use jt5295::{console, end, println, rt, time};

#[path = "../../../../apx/src/card.rs"]
#[allow(dead_code)]
mod card;
use card::{Card, CardError, Mode};

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("PANIC: {info}");
    console::flush();
    loop {}
}

#[repr(align(32))]
#[derive(Clone, Copy)]
#[allow(dead_code)]
struct Aligned([u8; 32]);

/// KB/s.
fn speed(bytes: usize, from: u32) -> u32 {
    let ticks = time::ticks().wrapping_sub(from).max(1);
    (bytes as u64 * time::HZ as u64 / ticks as u64 / 1024) as u32
}

fn try_all() -> Result<(), CardError> {
    let card = match Card::mount() {
        Err(CardError::NoFilesystem) => {
            let from = time::ticks();
            let card = Card::format()?;
            println!("card: formatted in {} ticks", time::ticks().wrapping_sub(from));
            card
        }
        r => r?,
    };
    println!("card: {} KB, {} KB free", card.bytes() >> 10, card.free_bytes()? >> 10);
    assert!(matches!(Card::mount(), Err(CardError::InUse)));
    for e in card.read_dir("/")? {
        let e = e?;
        println!("card: {}{} {}", e.name, if e.is_dir { "/" } else { "" }, e.size);
    }
    match card.create_dir("/TEST") {
        Ok(()) | Err(CardError::Exists) => {}
        Err(e) => return Err(e),
    }

    // a big file, in pieces of 32 KB
    let mut memory = vec![Aligned([0; 32]); 1024];
    // SAFETY: 32 bytes each, and nothing else.
    let piece = unsafe { core::slice::from_raw_parts_mut(memory.as_mut_ptr().cast::<u8>(), 32768) };
    const PIECES: u32 = 32;
    let from = time::ticks();
    let mut f = card.open_with("/TEST/a big file with a long name.bin", Mode::Replace)?;
    for n in 0..PIECES {
        piece.iter_mut().enumerate().for_each(|(i, b)| *b = (i as u32 ^ i as u32 >> 8 ^ n) as u8);
        f.write(piece)?;
    }
    f.close()?;
    println!("card: written at {} KB/s", speed(PIECES as usize * 32768, from));
    let from = time::ticks();
    let mut f = card.open("/test/A BIG FILE WITH A LONG NAME.BIN")?;
    assert_eq!(f.len(), PIECES as u64 * 32768);
    for n in 0..PIECES {
        assert_eq!(f.read(piece)?, 32768);
        assert!(piece.iter().enumerate().step_by(509).all(|(i, b)| *b == (i as u32 ^ i as u32 >> 8 ^ n) as u8));
    }
    println!("card: read at {} KB/s", speed(PIECES as usize * 32768, from));
    f.seek(5 * 32768 + 100)?;
    let mut two = [0; 2];
    f.read(&mut two)?;
    assert_eq!(two, [100 ^ 5, 101 ^ 5]);
    f.close()?;

    // small pieces, odd addresses, two files at a time
    let from = time::ticks();
    let mut a = card.open_with("/TEST/été.txt", Mode::Replace)?;
    let mut b = card.open_with("/TEST/LOG.TXT", Mode::Append)?;
    assert!(matches!(card.open("/TEST/LOG.TXT"), Err(CardError::Locked)));
    let mut want = Vec::new();
    for n in 0..500 {
        let line = format!("line {n} of the text\n");
        a.write(line.as_bytes())?;
        b.write(&line.as_bytes()[3..])?;
        want.extend(line.bytes());
    }
    a.close()?;
    println!("card: 1000 small writes in {} ticks", time::ticks().wrapping_sub(from));
    assert!(card.read("/TEST/ÉTÉ.TXT")? == want);
    let mut odd = vec![0; 1025];
    let mut f = card.open("/TEST/été.txt")?;
    let n = f.read(&mut odd[1..])?;
    assert!(odd[1..1 + n] == want[..1024]);
    drop(f);

    for n in 0..20 {
        card.open_with(&format!("/TEST/photo number {n}.jpg"), Mode::CreateNew)?.write(&want[..n * 100])?;
    }
    for n in 0..10 {
        card.remove(&format!("/TEST/photo number {n}.jpg"))?;
    }
    card.rename("/TEST/photo number 10.jpg", "/moved.jpg")?;
    let mut names: Vec<String> = card.read_dir("/TEST")?.map(|e| e.map(|e| e.name)).collect::<Result<_, _>>()?;
    names.sort();
    println!("card: {} names, {} first; stack left {}", names.len(), names[0], rt::stack_left());
    // left open: the end of the program closes it
    core::mem::forget(b);
    core::mem::forget(card);
    Ok(())
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    console::init();
    match try_all() {
        Ok(()) => println!("card: done"),
        Err(e) => println!("card: {e:?}"),
    }
    end::to_loader();
    0
}
