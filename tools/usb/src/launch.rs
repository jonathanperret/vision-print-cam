//! Loads a program into the camera's RAM over USB and starts it. Nothing is written to the flash.
use crate::cam::Cam;
use crate::error::{Error, Kind, Result};
use crate::program::{self, BOARD, RAM_BASE, RAM_END};
use crate::{Host, Outcome, apxd, claim};
use serde_json::{Map, Value};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const USAGE: &str = "\
launch DIR/build/NAME.elf --who \"SESSION\" --what \"WHAT FOR\"    load a program into the camera's RAM and start it
launch DIR/build/NAME.elf --dry-run                            check the file, print the plan, touch nothing

Only one session at a time has the camera (`claim`): this takes or renews the claim, and does nothing if another has it.
Each piece of the program is sent once, zeros included, and verified. Nothing else is written, and nothing at all to the flash.
A file for another camera is refused.

Needs the broker (`broker`, as root) and the camera on, with a card it accepts, plugged in; --dry-run needs neither. An image that keeps
the card as a USB disk is sent to the loader by a vendor request; --scsi uses the stock command 0xDA through the broker instead.
To get the stock firmware back afterwards: hold POWER 3 s, `apxd reboot`, or unplug and power-cycle.";

const WRITE_CHUNK: usize = 0x200;

#[derive(Default)]
struct Options {
    program: String,
    dry_run: bool,
    scsi: bool,
    who: String,
    what: Option<String>,
}
fn options(args: &[String]) -> std::result::Result<Options, String> {
    let mut found = Options::default();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value.to_string())),
            _ => (arg.as_str(), None),
        };
        let mut value = || inline.clone().or_else(|| args.next().cloned()).ok_or(format!("{name} needs a value"));
        match name {
            "--who" => found.who = value()?,
            "--what" => found.what = Some(value()?),
            "--dry-run" if inline.is_none() => found.dry_run = true,
            "--scsi" if inline.is_none() => found.scsi = true,
            _ if !name.starts_with('-') && found.program.is_empty() => found.program = arg.clone(),
            _ => return Err(format!("{arg:?} not understood\n{USAGE}")),
        }
    }
    if found.program.is_empty() { Err(USAGE.into()) } else { Ok(found) }
}

/// Write and read back; only blocks that differ from what is already there are sent.
fn write(cam: &mut Cam, address: u32, data: &[u8]) -> Result<()> {
    let end = address as u64 + data.len() as u64;
    if address < RAM_BASE || end > RAM_END as u64 {
        return Err(Error::new("a piece is outside the RAM"));
    }
    let (started, mut sent) = (Instant::now(), 0);
    let have = cam.read(address, data.len())?;
    for (n, (block, old)) in data.chunks(WRITE_CHUNK).zip(have.chunks(WRITE_CHUNK)).enumerate() {
        if block != old {
            cam.write_once(address + (n * WRITE_CHUNK) as u32, block)?;
            sent += block.len();
        }
    }
    if cam.read(address, data.len())? != data {
        return Err(Error::new("read-back mismatch"));
    }
    println!("  piece: 0x{address:08x} + {} bytes, {sent} sent, verified ({:.1} s)", data.len(), started.elapsed().as_secs_f64());
    Ok(())
}

/// After the launch: ask the image who it is (no root needed). The root broker does not see the new device.
fn watch(host: &Host, seconds: u64) -> bool {
    let (until, mut note) = (Instant::now() + Duration::from_secs(seconds), None);
    while Instant::now() < until {
        match apxd::Client::connect(host).and_then(|mut client| client.info()) {
            Ok(info) => {
                let some: Map<String, Value> =
                    ["board", "build_id", "cpu_hz_estimate"].map(|k| (k.to_string(), info[k].clone())).into_iter().collect();
                println!("  the image answers: {}", Value::Object(some));
                return true;
            }
            Err(why) if note.as_ref() != Some(&why) => {
                println!("  image not answering yet: {why}");
                note = Some(why);
            }
            Err(_) => {}
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    false
}

/// If one of our images is running, send it back to the BootROM loader (which waits only about 3 s) and take the loader.
fn from_running_image(host: &Host, cam: &mut Cam) -> Result<bool> {
    let Ok(mut client) = apxd::Client::connect(host) else { return Ok(false) };
    let info = client.info()?;
    let board = info["board"].as_str().unwrap_or("");
    if !board.starts_with(BOARD) {
        return Err(Error::new(format!("a {board:?} image is running on the camera, not one for {BOARD}")));
    }
    println!("an image for {board} is running; sending it back to the BootROM loader");
    if client.is_disk() {
        (host.unmount)();
    }
    if let Err(why) = client.bootrom() {
        println!("  no reply to the request ({why}); waiting for the loader anyway");
    }
    drop(client);
    cam.wait_loader(25)?;
    Ok(true)
}

fn reach_loader(host: &Host, cam: &mut Cam, scsi: bool) -> Result<()> {
    if !scsi && from_running_image(host, cam)? {
        return Ok(());
    }
    (host.unmount)();
    if cam.from_disk()? {
        return Ok(());
    }
    if cam.seen()?.iter().any(|id| id == "1908:3319") {
        println!("the BootROM loader is already on the bus"); // an image was sent back to it
        return cam.wait_loader(8);
    }
    cam.stock_session()?;
    cam.enter_loader()
}

fn start(cam: &mut Cam, program: &program::Program) -> Result<()> {
    for (address, contents) in &program.pieces {
        write(cam, *address, contents)?;
    }
    cam.read(RAM_BASE, 0x2000)?; // as the reference loader does before the jump
    println!("starting the image at 0x{:08x}", program.entry);
    match cam.call(program.entry, RAM_BASE, 16, 3000) {
        Err(why) if why.kind != Kind::Error => {
            println!("  the loader stopped answering ({why}), which is expected: the image has taken over USB");
            Ok(())
        }
        other => other.map(drop),
    }
}

pub fn main(host: &Host, args: &[String]) -> Outcome {
    let options = options(args)?;
    let path = Path::new(&options.program).canonicalize().ok().filter(|p| p.is_file());
    let path = path.ok_or_else(|| format!("no file at {}", options.program))?;
    let program = program::load(&path)?;
    println!("{}\n  board {BOARD}, build {}", path.display(), program.build);
    for (address, contents) in &program.pieces {
        println!("  0x{address:08x}..0x{:08x} {} bytes", address + contents.len() as u32, contents.len());
    }
    println!("  entry 0x{:08x}. Nothing goes to the flash or the card.", program.entry);
    if options.dry_run {
        println!("dry run: no USB device and no socket is opened");
        return Ok(0);
    }
    if options.who.is_empty() && std::env::var("CLAUDECODE").is_ok_and(|v| !v.is_empty()) {
        return Err("say which session launches: --who \"SESSION\" --what \"WHAT FOR\" (see `claim`)".into());
    }
    let who = if options.who.is_empty() { "owner" } else { &options.who };
    if let Some(other) = claim::take(&host.run, who, options.what.as_deref().unwrap_or("a test"), 30.0)? {
        return Err(format!("the camera is taken by {other}\nnothing was changed on the camera"));
    }
    let mut cam = Cam::connect(host)?;
    if let Err(why) = reach_loader(host, &mut cam, options.scsi) {
        cam.release();
        return Err(format!("{why}\nnothing was changed on the camera"));
    }
    if let Err(why) = start(&mut cam, &program) {
        cam.release();
        return Err(format!("STOPPED before the image was started: {why}\nthe camera returns to its firmware by itself"));
    }
    cam.release();
    let seconds = std::env::var("RAMLAUNCH_WATCH").ok().and_then(|s| s.parse().ok()).unwrap_or(25);
    if !watch(host, seconds) {
        println!("the image did not answer over USB in {seconds} s; look at the screen");
    }
    println!("Look at the screen. To return to the stock firmware: hold POWER 3 s, or unplug and power-cycle.");
    Ok(0)
}

/// What a command prints, if it ends well within 30 seconds.
fn output(command: &mut Command) -> std::io::Result<String> {
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let mut pipe = child.stdout.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        std::io::Read::read_to_string(&mut pipe, &mut text).map(|_| text)
    });
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(status) = child.try_wait()? {
            let text = reader.join().unwrap_or(Ok(String::new()))?;
            return if status.success() { Ok(text) } else { Err(std::io::Error::other(format!("diskutil: {status}"))) };
        }
        if Instant::now() > until {
            child.kill()?;
            child.wait()?;
            return Err(std::io::Error::other("diskutil took too long"));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
/// The <string>s of a property list between `<key>KEY</key>` and the end of its value.
fn strings<'a>(plist: &'a str, key: &str, end: &str) -> Vec<&'a str> {
    let Some((_, value)) = plist.split_once(&format!("<key>{key}</key>")) else { return Vec::new() };
    let value = value.split(end).next().unwrap_or("");
    value.split("<string>").skip(1).filter_map(|s| s.split("</string>").next()).collect()
}
/// Unmounts the camera's card if macOS has it: the disk is about to go.
pub fn unmount_disk() {
    let diskutil = |args: &[&str]| output(Command::new("diskutil").args(args));
    let work = || -> std::io::Result<()> {
        let list = diskutil(&["list", "-plist", "external", "physical"])?;
        for disk in strings(&list, "WholeDisks", "</array>") {
            let info = diskutil(&["info", "-plist", disk])?;
            if strings(&info, "MediaName", "</string>").iter().any(|name| name.contains("Camera card")) {
                println!("unmounting {disk}: {}", diskutil(&["unmountDisk", disk]).map_or_else(|e| e.to_string(), |t| t.trim().into()));
            }
        }
        Ok(())
    };
    if let Err(why) = work() {
        println!("the disk was not unmounted ({why}); going on");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn property_lists() {
        let list = "<dict><key>WholeDisks</key>\n<array>\n<string>disk4</string><string>disk5</string></array><key>X</key><string>no</string>";
        assert_eq!(strings(list, "WholeDisks", "</array>"), ["disk4", "disk5"]);
        assert_eq!(strings("<key>MediaName</key>\n<string>A Camera card</string><string>b</string>", "MediaName", "</string>"), ["A Camera card"]);
        assert!(strings(list, "MediaName", "</string>").is_empty());
    }

    #[test]
    fn command_line() {
        let parse = |line: &str| options(&line.split(' ').map(String::from).collect::<Vec<_>>());
        let got = parse("a.elf --who me --what=b=c --scsi").unwrap();
        assert_eq!((got.program.as_str(), got.who.as_str(), got.what.as_deref(), got.scsi, got.dry_run), ("a.elf", "me", Some("b=c"), true, false));
        for bad in ["a.elf --dry", "a.elf b.elf", "--dry-run", "a.elf --who", "a.elf --dry-run=no"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}
