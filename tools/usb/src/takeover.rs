//! Starts a program without the BootROM's loader, and so without root: the loader is a disk, which macOS keeps for itself, while the debug link of our
//! programs is not. The camera is restarted, whatever program of ours is running, and the application in its flash takes the new one
//! (rust-sdk/jt5295/src/usb/load.rs): it stops everything but the link and says what memory is free, the new program is written there with the
//! few instructions that put it in its place (mover.s), and the application ends by entering those.
use crate::Host;
use crate::apxd::Client;
use crate::error::{Error, Kind, Result};
use crate::program::{BOARD, Program};
use std::ops::Range;
use std::time::{Duration, Instant};

/// Where those instructions go: 8 KB that no program of ours has anything in (rust-sdk/apx/apx.ld); in the launcher, the end of the stack.
const MOVER: Range<u32> = 0x023e_9000..0x023e_b000;

/// mover.s.
const CODE: &[u32] = &[
    0x9ca4_0108, 0x8485_0000, 0x84c5_0004, 0x9ca5_0008, 0xb8c6_0004, 0xe0c5_3000, 0xa8e5_0000, 0xe407_3000,
    0x1000_0012, 0x1500_0000, 0x8507_0000, 0x8567_0004, 0x8587_0008, 0xe18b_6000, 0xe40b_6000, 0x1000_0008,
    0x1500_0000, 0x85a8_0000, 0xd40b_6800, 0x9d08_0004, 0x9d6b_0004, 0x03ff_fff9, 0x1500_0000, 0x9ce7_0010,
    0x03ff_ffef, 0x1500_0000, 0xe405_3000, 0x1000_0011, 0x1500_0000, 0x8565_0004, 0x8585_0008, 0xe16b_6000,
    0x8585_000c, 0xe18b_6000, 0xe40b_6000, 0x1000_0006, 0x1500_0000, 0xd40b_0000, 0x9d6b_0004, 0x03ff_fffb,
    0x1500_0000, 0x9ca5_0010, 0x03ff_fff0, 0x1500_0000, 0x1960_0200, 0x19a0_0240, 0x9de0_00ff, 0xc060_781c,
    0xc060_580c, 0xc060_781c, 0xc060_5814, 0x9d6b_1000, 0xe42b_6800, 0x13ff_fffa, 0x1500_0000, 0xb560_1800,
    0xa56b_fffe, 0xc060_5800, 0xb560_2000, 0xa56b_fffe, 0xc080_5800, 0xa823_0000, 0xa8e0_0000, 0xa900_0000,
    0x4400_2000, 0x1500_0000,
];

pub enum Outcome {
    /// The program was started.
    Started,
    /// Not this way: why. The loader's is still open.
    Not(String),
}

/// A piece of the program: where it is kept, where it goes, what is sent of it, how many zeros follow.
struct Piece<'a> {
    from: u32,
    to: u32,
    bytes: &'a [u8],
    cleared: u32,
}
fn overlap(a: &Range<u32>, b: &Range<u32>) -> bool {
    a.start < b.end && b.start < a.end
}

/// The pieces side by side in `free`, so that they can be copied one after the other, each from its first word on, without one going over
/// what is still to be copied.
fn place<'a>(program: &'a Program, free: &Range<u32>) -> std::result::Result<Vec<Piece<'a>>, &'static str> {
    let mut pieces: Vec<Piece> = Vec::new();
    for (to, contents) in &program.pieces {
        let used = contents.iter().rposition(|&b| b != 0).map_or(0, |last| (last + 1).next_multiple_of(4));
        let all = contents.len().next_multiple_of(4);
        if to % 4 != 0 || used > contents.len() {
            return Err("this program is not made of whole words");
        }
        if overlap(&MOVER, &(*to..to + all as u32)) {
            return Err("this program has something where the instructions that copy it would be");
        }
        pieces.push(Piece { from: 0, to: *to, bytes: &contents[..used], cleared: (all - used) as u32 });
    }
    let total: u32 = pieces.iter().map(|p| p.bytes.len() as u32).sum();
    if total > free.end - free.start {
        return Err("the program that is running leaves too little memory free for this one");
    }
    for start in [(free.end - total) & !3, free.start] {
        let mut at = start;
        for p in &mut pieces {
            p.from = at;
            at += p.bytes.len() as u32;
        }
        let good = pieces.iter().enumerate().all(|(n, p)| {
            let (length, goes) = (p.bytes.len() as u32, p.to..p.to + p.bytes.len() as u32);
            (p.to <= p.from || !overlap(&goes, &(p.from..p.from + length))) && pieces[n + 1..].iter().all(|q| !overlap(&goes, &(q.from..q.from + q.bytes.len() as u32)))
        });
        if good {
            return Ok(pieces);
        }
    }
    Err("the free memory is where this program goes")
}

/// Has the running program stop all it does. The link may go and come back meanwhile: a disk becomes the debug link.
fn make_way(host: &Host, mut client: Client) -> Result<Option<(Client, Range<u32>)>> {
    match client.make_way() {
        Ok(Some(free)) => return Ok(Some((client, free))),
        Ok(None) => {}
        // not the application, or one from before there was such a request
        Err(why) if why.kind == Kind::ReplyError => return Ok(None),
        Err(why) => return Err(why),
    }
    drop(client);
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        std::thread::sleep(Duration::from_millis(100));
        let why = match Client::connect(host).and_then(|mut client| Ok((client.make_way()?, client))) {
            Ok((Some(free), client)) => return Ok(Some((client, free))),
            Ok((None, _)) => Error::new("it goes on"),
            Err(why) => why,
        };
        if Instant::now() > until {
            return Err(Error::new(format!("the program that is running did not stop: {why}")));
        }
    }
}

/// Restarts the camera and waits for the program in its flash. False: it is the stock firmware, which has no debug link.
fn restart(host: &Host, mut client: Client) -> Result<bool> {
    client.reboot()?;
    drop(client);
    println!("the camera restarts");
    let (until, mut gone) = (Instant::now() + Duration::from_secs(15), false);
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(100));
        match Client::connect(host).and_then(|mut client| client.info()) {
            // it was seen to go: this is the one that came after
            Ok(info) if gone => {
                println!("  the program in the flash answers: build {}", info["build_id"].as_str().unwrap_or("?"));
                return Ok(true);
            }
            Ok(_) => {}
            Err(_) => gone = true,
        }
    }
    if gone { Ok(false) } else { Err(Error::new("the program that is running does not end")) }
}

/// Writes and reads back.
fn send(client: &mut Client, address: u32, bytes: &[u8]) -> Result<()> {
    client.write(address, bytes)?;
    if client.memory(address, bytes.len())? == bytes { Ok(()) } else { Err(Error::new("read-back mismatch")) }
}

/// Restarts the camera, then through the program in its flash.
pub fn launch(host: &Host, program: &Program) -> Result<Outcome> {
    let not = |why: &str| Ok(Outcome::Not(why.into()));
    let Ok(mut client) = Client::connect(host) else { return not("none of our programs is running") };
    let info = client.info()?;
    let board = info["board"].as_str().unwrap_or("");
    if !board.starts_with(BOARD) {
        return Err(Error::new(format!("a {board:?} image is running on the camera, not one for {BOARD}")));
    }
    if client.is_disk() {
        (host.unmount)();
    }
    if !restart(host, client)? {
        return not("the program in the flash has no debug link");
    }
    let client = Client::connect(host)?;
    let Some((mut client, free)) = make_way(host, client)? else { return not("the program in the flash does not take others") };
    println!("  it has stopped; free: 0x{:08x}..0x{:08x}", free.start, free.end);
    let pieces = match place(program, &free) {
        Ok(pieces) => pieces,
        Err(why) => return not(why),
    };
    let words = |words: &[u32]| words.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>();
    let mut mover = words(CODE);
    mover.extend(words(&[program.entry, pieces.len() as u32]));
    for p in &pieces {
        let started = Instant::now();
        send(&mut client, p.from, p.bytes)?;
        println!("  piece: 0x{:08x} + {} bytes, {} sent, verified ({:.1} s)", p.to, p.bytes.len() as u32 + p.cleared, p.bytes.len(), started.elapsed().as_secs_f64());
        mover.extend(words(&[p.from, p.to, p.bytes.len() as u32, p.cleared]));
    }
    send(&mut client, MOVER.start, &mover)?;
    println!("starting the image at 0x{:08x}", program.entry);
    client.jump(MOVER.start)?;
    Ok(Outcome::Started)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn program(pieces: &[(u32, usize, usize)]) -> Program {
        let one = |&(at, bytes, zeros): &(u32, usize, usize)| (at, [vec![1; bytes], vec![0; zeros]].concat());
        Program { pieces: pieces.iter().map(one).collect(), ..crate::program::load(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../rust-sdk/example/build/hello.elf"))).unwrap() }
    }
    /// CODE is what the assembler makes of mover.s; not looked at without the compiler.
    #[test]
    fn code() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
        let (tools, out) = (format!("{root}/rust-sdk/toolchain/bin/or1k-appotech-elf-"), std::env::temp_dir().join(format!("vpc-mover-{}", std::process::id())));
        if !std::path::Path::new(&format!("{tools}as")).exists() {
            return println!("no assembler");
        }
        let run = |tool: &str, args: &[&str]| assert!(std::process::Command::new(format!("{tools}{tool}")).args(args).status().unwrap().success());
        let (object, raw) = (out.with_extension("o"), out.with_extension("bin"));
        run("as", &["-EL", "-o", object.to_str().unwrap(), concat!(env!("CARGO_MANIFEST_DIR"), "/src/mover.s")]);
        run("objcopy", &["-O", "binary", "-j", ".text", object.to_str().unwrap(), raw.to_str().unwrap()]);
        let made = std::fs::read(&raw).unwrap();
        let _ = (std::fs::remove_file(object), std::fs::remove_file(raw));
        assert!(made == CODE.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>());
    }
    #[test]
    fn places() {
        let free = 0x0210_0000..0x0220_0000;
        // at the end, side by side
        let p = program(&[(0x0200_0000, 0x1000, 0x20), (0x0230_0000, 0x800, 0)]);
        let got = place(&p, &free).unwrap();
        assert_eq!((got[0].from, got[0].bytes.len(), got[0].cleared, got[1].from), (0x021f_e800, 0x1000, 0x20, 0x021f_f800));
        // down over itself is good, up over itself is not
        assert!(place(&program(&[(0x0200_0000, 0x10_0000, 0)]), &free).is_ok());
        assert!(place(&program(&[(0x0210_0800, 0x10_0000, 0)]), &free).is_err());
        // the first piece may not go over the second; at the start of the memory it does not
        assert_eq!(place(&program(&[(0x021f_f000, 0x800, 0), (0x0200_0000, 0x1000, 0)]), &free).unwrap()[0].from, 0x0210_0000);
        // too big, and where the last instructions are, its zeros included
        assert!(place(&program(&[(0x0200_0000, 0x10_0004, 0)]), &free).is_err());
        assert!(place(&program(&[(0x0200_0000, 4, 0x3e_9000)]), &free).is_err());
    }
}
