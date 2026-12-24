//! Read-only dump of the camera in stock mode: the BootROM and the whole SPI flash, twice. Nothing is written to the flash; the code
//! uploaded to read it cannot (reader.rs).
use crate::broker::give_back;
use crate::cam::{Cam, ROM, ROM_BASE, sha256};
use crate::error::Result;
use crate::scsi::hex;
use crate::{Host, Outcome, reader, time};
use std::path::PathBuf;
use std::time::Instant;

const USAGE: &str = "\
camdump      read the BootROM and the whole flash, twice, into ~/Backups/print-camera-211646/dump-DATE

Read only. Needs the camera in stock mode and the broker running, or to be run as root itself. Do not interrupt it. A power cycle
returns the camera to its normal firmware.";

const ENTRY: u32 = 0x2000;
const REQUEST: u32 = 0x3400;
const CHUNK: usize = 480;

fn upload(cam: &mut Cam, address: u32, data: &[u8]) -> Result<()> {
    for (n, part) in data.chunks(256).enumerate() {
        cam.write_once(address + 256 * n as u32, part)?;
    }
    Ok(())
}
enum Ask {
    Identify,
    Read(u32, usize),
}
/// One request to the reader: its status and data.
fn request(cam: &mut Cam, ask: Ask) -> Result<(u32, Vec<u8>)> {
    let (command, address, length) = match ask {
        Ask::Identify => (0, 0, 3),
        Ask::Read(address, length) => (1, address, length),
    };
    let block: Vec<u8> = [reader::MAGIC, 1, command, address, length as u32, 1, 0].iter().flat_map(|w| w.to_le_bytes()).collect();
    upload(cam, REQUEST, &block)?;
    cam.call(ENTRY, REQUEST, 24, 30000)?;
    let status = cam.read_once(REQUEST + 20, 4)?;
    let status = status.try_into().map_or(!0, u32::from_le_bytes);
    Ok((status, cam.read_once(REQUEST + 28, length)?))
}

/// What was read, and why it stopped early if it did.
fn read_flash(cam: &mut Cam, size: usize, label: &str) -> (Vec<u8>, Option<String>) {
    let (mut data, started) = (Vec::with_capacity(size), Instant::now());
    while data.len() < size {
        let count = CHUNK.min(size - data.len());
        match request(cam, Ask::Read(data.len() as u32, count)) {
            Ok((0, part)) if part.len() == count => data.extend(part),
            Ok((status, part)) => {
                let why = format!("stopped at 0x{:x}: status 0x{status:x}, {} bytes", data.len(), part.len());
                return (data, Some(why));
            }
            Err(why) => {
                let why = format!("stopped at 0x{:x}: {why}", data.len());
                return (data, Some(why));
            }
        }
        if data.len() % 0x20000 < CHUNK {
            let rate = data.len() as f64 / started.elapsed().as_secs_f64() / 1024.0;
            println!("  {label}: {} / {} KiB, {rate:.0} KiB/s", data.len() / 1024, size / 1024);
        }
    }
    (data, None)
}

struct Output(PathBuf);
impl Output {
    fn save(&self, name: &str, data: &[u8]) -> std::result::Result<(), String> {
        let path = self.0.join(name);
        std::fs::write(&path, data).map_err(|why| format!("{}: {why}", path.display()))?;
        give_back(&path);
        println!("saved {name}: {} bytes, sha256 {}", data.len(), sha256(data));
        Ok(())
    }
}

/// Ok: what went well; Err: why it stopped. In both cases the camera is released by the caller.
fn dump(cam: &mut Cam, output: &Output) -> std::result::Result<(), String> {
    let text = |why: crate::error::Error| why.to_string();
    cam.stock_session().and_then(|_| cam.enter_loader()).map_err(|why| format!("{why}\nnothing was read"))?;
    let rom = cam.read(ROM_BASE, ROM.len()).map_err(text)?;
    output.save("bootrom.bin", &rom)?;
    if rom != ROM {
        return Err("BootROM: DIFFERS from the published JT5295 BootROM\nnot uploading any code to a chip with an unknown BootROM; stop".into());
    }
    println!("BootROM: identical to the published JT5295 BootROM");
    let code = reader::build(ENTRY);
    upload(cam, ENTRY, &code).map_err(text)?;
    if cam.read_once(ENTRY, code.len()).map_err(text)? != code {
        return Err("payload read-back mismatch; stop".into());
    }
    println!("flash reader uploaded to RAM and verified ({} bytes)", code.len());
    let (status, id) = request(cam, Ask::Identify).map_err(text)?;
    println!("flash chip JEDEC id {} (status 0x{status:x})", hex(&id));
    let size = match id[..] {
        [maker, _, size @ 0x15..=0x17] if status == 0 && maker != 0 && maker != 0xff => 1 << size,
        _ => return Err("no usable flash id; stop".into()),
    };
    println!("flash size {} KiB; reading it twice", size / 1024);
    let mut passes = Vec::new();
    for n in 1..=2 {
        let (data, error) = read_flash(cam, size, &format!("pass {n}"));
        if let Some(why) = error {
            output.save(&format!("flash-{n}.partial"), &data)?;
            return Err(format!("pass {n} INCOMPLETE: {why}"));
        }
        output.save(&format!("flash-{n}.bin"), &data)?;
        passes.push(data);
    }
    match passes[0].iter().zip(&passes[1]).filter(|(a, b)| a != b).count() {
        0 => Ok(()),
        n => Err(format!("RESULT: the two passes differ in {n} bytes; not a trustworthy backup.")),
    }
}

pub fn main(host: &Host, args: &[String]) -> Outcome {
    if !args.is_empty() {
        return Err(USAGE.into());
    }
    let parent = host.home.join("Backups/print-camera-211646");
    let output = Output(parent.join(format!("dump-{}", time::local(time::now(), c"%Y%m%d-%H%M%S"))));
    let mut cam = Cam::connect(host)?;
    std::fs::create_dir_all(&output.0).map_err(|why| format!("{}: {why}", output.0.display()))?;
    for folder in [parent.parent().unwrap(), &parent, &output.0] {
        give_back(folder);
    }
    let result = dump(&mut cam, &output);
    cam.release();
    match &result {
        Ok(()) => println!("RESULT: both passes identical. Power-cycle the camera to return to its firmware."),
        Err(why) => println!("{why}"),
    }
    println!("output folder: {}", output.0.display());
    Ok(if result.is_ok() { 0 } else { 2 })
}
