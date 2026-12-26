//! Starts a program without the BootROM's loader, and so without root: the loader is a disk, which macOS keeps for itself, while the debug link of our
//! programs is not. The program that is running is sent the receiver (../../../rust-sdk/receiver), then asked to go to the loader as always: it closes
//! its files and puts its devices away, and its last jump, changed in the RAM, leads to the receiver instead. That one takes the new program.
use crate::apxd::{self, Client};
use crate::error::{Error, Kind, Result};
use crate::program::{self, BOARD, Program, RAM_BASE};
use crate::Host;
use std::time::{Duration, Instant};

const RECEIVER: &[u8] = include_bytes!("../../../rust-sdk/receiver/build/receiver.elf");
/// From here up everything is the receiver's (its receiver.ld).
const OURS: u32 = 0x023e_9000;
/// Where the stack of a program begins, and what its start-up fills it with; up to HIGH the receiver's file lies over its unused end.
const STACK: u32 = 0x023e_b000;
const HIGH: u32 = 0x023f_9000;
const PAINT: u32 = 0xa5a5_a5a5;
/// The launcher's own code: it uses its kernel, which is at HIGH, all the time.
const LAUNCHER: u32 = 0x023b_3000;

/// The end of `jump_to_loader` (rust-sdk/jt5295/src/end.rs): `l.movhi r9, 0x0010`, `l.ori r9, r9, 0x385c`, `l.jr r9`.
const TO_LOADER: [u32; 3] = [0x1920_0010, 0xa929_385c, 0x4400_4800];
/// find.s.
const FIND: &[u32] = &[
    0x9d60_0000, 0x9de0_ffff, 0x85a3_0000, 0xe1ad_7805, 0xe42d_2800, 0x1000_0018, 0x1500_0000, 0x85a3_0004,
    0xe1ad_7805, 0xe42d_3000, 0x1000_0013, 0x1500_0000, 0x85a3_0008, 0xe1ad_7805, 0xe42d_3800, 0x1000_000e,
    0x1500_0000, 0x9d6b_0001, 0xbc08_0000, 0x1000_000a, 0x1500_0000, 0xb9a8_0050, 0x1a20_1920, 0xe1ad_8804,
    0xd403_6800, 0xa5a8_ffff, 0x1a20_a929, 0xe1ad_8804, 0xd403_6804, 0x9c63_0004, 0xe483_2000, 0x13ff_ffe3,
    0x1500_0000, 0x4400_4800, 0x1500_0000,
];
/// `l.ori r11, r9, 0`, `l.jr r9`, `l.nop`: where it was called from.
const CALLER: &[u32] = &[0xa969_0000, 0x4400_4800, 0x1500_0000];

// the receiver's own requests
const CLEAR: u8 = 48;
const START: u8 = 49;

pub enum Outcome {
    /// The program is running.
    Started,
    /// Not this way, and nothing was changed: why.
    Not(String),
}

fn find(client: &mut Client, becomes: u32) -> Result<u32> {
    let [a, b, c] = TO_LOADER;
    // two words less: the last ones read are inside
    client.call(FIND, [RAM_BASE, OURS - 8, !a, !b, !c, becomes])
}

/// Why this program cannot take the receiver, if so.
fn obstacle(client: &mut Client, receiver: &Program) -> Result<Option<String>> {
    let caller = match client.call(CALLER, [0; 6]) {
        Ok(caller) => caller,
        // before 2026-12-25 there was no such request
        Err(why) if why.kind == Kind::ReplyError => return Ok(Some("the program that is running is too old for it".into())),
        Err(why) => return Err(why),
    };
    if caller >= LAUNCHER {
        return Ok(Some("the launcher is running".into()));
    }
    if find(client, 0)? == 0 {
        return Ok(Some("the program that is running has no way to the loader that can be changed".into()));
    }
    for (address, contents) in &receiver.pieces {
        let (from, to) = ((*address).max(STACK), (address + without_zeros(contents) as u32).min(HIGH));
        if from < to && client.memory(from, (to - from) as usize)?.chunks_exact(4).any(|w| w != PAINT.to_le_bytes()) {
            return Ok(Some("the program that is running has used too much of its stack".into()));
        }
    }
    Ok(None)
}

/// Writes a piece and reads it back.
fn send(client: &mut Client, address: u32, contents: &[u8]) -> Result<()> {
    let mut whole = contents.to_vec();
    whole.resize(contents.len().next_multiple_of(4), 0);
    client.write(address, &whole)?;
    if client.memory(address, whole.len())? != whole { Err(Error::new("read-back mismatch")) } else { Ok(()) }
}

/// What a file has of a piece without the zeros at its end, in words.
fn without_zeros(contents: &[u8]) -> usize {
    contents.iter().rposition(|&b| b != 0).map_or(0, |last| (last + 1).next_multiple_of(4).min(contents.len()))
}

fn wait(host: &Host, receiver: &Program) -> Result<Client> {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        std::thread::sleep(Duration::from_millis(100));
        // it answers as any program does: its build tells it from the one before
        let why = match Client::connect(host).and_then(|mut client| Ok((client.info()?, client))) {
            Ok((info, client)) if info["build_id"] == receiver.build.as_str() => return Ok(client),
            Ok(_) => Error::new("the program before is still running"),
            Err(why) => why,
        };
        if Instant::now() > until {
            return Err(Error::new(format!("the receiver did not come up: {why}")));
        }
    }
}

fn load(client: &mut Client, program: &Program) -> Result<()> {
    for (address, contents) in &program.pieces {
        let (started, sent) = (Instant::now(), without_zeros(contents));
        send(client, *address, &contents[..sent])?;
        let (mut at, end) = (address + sent as u32, address + contents.len() as u32);
        while end - at >= 1024 {
            let count = ((end - at) / 1024).min(1024);
            client.command(CLEAR, at, count)?;
            at += count * 1024;
        }
        if at < end {
            send(client, at, &vec![0; (end - at) as usize])?;
        }
        println!("  piece: 0x{address:08x} + {} bytes, {sent} sent, verified ({:.1} s)", contents.len(), started.elapsed().as_secs_f64());
    }
    println!("starting the image at 0x{:08x}", program.entry);
    client.command(START, program.entry, 0)
}

/// Through the program that is running. An error: the camera was changed, and is on its way to a restart.
pub fn launch(host: &Host, program: &Program) -> Result<Outcome> {
    let not = |why: &str| Ok(Outcome::Not(why.into()));
    if program.pieces.iter().any(|(address, contents)| address + contents.len() as u32 > OURS) {
        return not("this program has something where the receiver would be");
    }
    let Ok(mut client) = apxd::Client::connect(host) else { return not("none of our programs is running") };
    let info = client.info()?;
    let board = info["board"].as_str().unwrap_or("");
    if !board.starts_with(BOARD) {
        return Err(Error::new(format!("a {board:?} image is running on the camera, not one for {BOARD}")));
    }
    let receiver = program::parse(RECEIVER).map_err(Error::new)?;
    if info["build_id"] != receiver.build.as_str() {
        match obstacle(&mut client, &receiver) {
            Ok(None) => {}
            Ok(Some(why)) => return Ok(Outcome::Not(why)),
            Err(why) => return Ok(Outcome::Not(why.to_string())),
        }
        println!("a program for {board} is running; it makes way for the new one");
        if client.is_disk() {
            (host.unmount)();
        }
        let leave = |client: &mut Client| -> Result<()> {
            for (address, contents) in &receiver.pieces {
                send(client, *address, &contents[..without_zeros(contents)])?;
            }
            find(client, receiver.entry)?;
            // The second call finds none left, and has first put the changed code where the processor reads it (the request does that).
            if find(client, 0)? != 0 {
                return Err(Error::new("the way to the loader could not be changed"));
            }
            if let Err(why) = client.bootrom() {
                println!("  no reply to the request ({why}); waiting for the receiver anyway");
            }
            Ok(())
        };
        if let Err(why) = leave(&mut client) {
            // the program must not go on with the launcher's kernel overwritten
            let _ = client.reboot();
            return Err(why);
        }
        drop(client);
        client = wait(host, &receiver)?;
    }
    if let Err(why) = load(&mut client, program) {
        let _ = client.reboot();
        return Err(why);
    }
    Ok(Outcome::Started)
}
