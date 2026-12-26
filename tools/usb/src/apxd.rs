//! Talks to a running image of ours (USB 1908:3319 "JT5295 SDK Debug") with the debug protocol, APXD version 1. No root needed.
//! The commands only read, or end the image. What writes and starts programs is for `launch` (takeover.rs).
use crate::bus::{self, Bus, Handle};
use crate::error::{Error, Result};
use crate::{Host, Outcome, signal, time};
use serde::Serialize;
use serde_json::Value;
use std::io::Write;
use std::time::{Duration, Instant};

const USAGE: &str = "\
apxd info | logs | follow | keys [SECONDS] | irq | read ADDR LENGTH [FILE] | reboot

Talks to a running image of ours; no root. An image that keeps the card as a USB disk, or is a webcam, answers info, logs, follow, read
and reboot too, by vendor requests on endpoint 0, with the disk mounted or not; no keys, no irq.
`follow` prints the log as it is written, until the image goes away or Ctrl-C; it also waits up to 60 s for the image to appear.
`keys` prints the key ladder's ADC value and the decoded key state whenever they change.
`irq` reads the interrupt registers: 4804 routing, 4800 enables, 480c pending line, 18 CPU enables.
`read` prints LENGTH bytes of memory at ADDR as 32-bit words (both in hex, multiples of 4), and writes them to FILE if given.
`reboot` asks the image to restart the camera, which brings the stock firmware back.";

const HEADER: usize = 24;
const MOST: usize = 4096;
const TIMEOUT: u32 = 2000;
const INFO: u8 = 0;
const READ: u8 = 1;
const WRITE: u8 = 2;
/// In the width: write although it is the program's own memory.
const RAW: u8 = 0x80;
const BOOTROM: u8 = 3;
const LOG: u8 = 4;
const GPIO: u8 = 6;
const SYSTEM: u8 = 7;
/// Those of a program that takes others (rust-sdk/jt5295/src/usb/load.rs).
const MAKE_WAY: u8 = 48;
const JUMP: u8 = 49;
const SYSTEM_REBOOT: u32 = 4;
const MEMORY: u8 = 0;
const REGISTERS: u8 = 2;

const VENDOR: u16 = 0x1908;
/// Where there is no debug link: the camera as a disk (3318; 3319, the loader's, in builds with the C SDK), and as a webcam.
const CONTROL_LINKS: [(u16, &str); 3] =
    [(0x3318, "JT5295 SDK Mass Storage"), (0x3319, "JT5295 SDK Mass Storage"), (0x3317, "JT5295 SDK Camera")];
const VENDOR_REQUEST: u8 = 0xa0;

enum Link {
    /// The debug interface, claimed.
    Bulk(u8),
    /// Vendor requests on endpoint 0. No interface is claimed, so macOS keeps them.
    Control,
}

pub struct Client {
    handle: Box<dyn Handle>,
    link: Link,
    sequence: u32,
    // the handle goes before the bus it is on
    _bus: Box<dyn Bus>,
}
impl Drop for Client {
    fn drop(&mut self) {
        if let Link::Bulk(interface) = self.link {
            let _ = self.handle.release(interface);
        }
    }
}

fn find_bulk(bus: &dyn Bus) -> Result<(Box<dyn Handle>, Link)> {
    let mut found = Vec::new();
    for device in bus.devices()?.into_iter().filter(|d| d.id() == (VENDOR, 0x3319)) {
        let handle = device.open()?;
        let interfaces = device.interfaces(handle.configuration()?)?;
        let debug = interfaces.iter().find(|i| {
            let mut ends: Vec<u8> = i.endpoints.iter().map(|e| e.address).collect();
            ends.sort();
            i.class.0 == 0xff && ends == [1, 0x81] && i.endpoints.iter().all(|e| e.attributes & 3 == 2)
        });
        found.extend(debug.map(|i| (handle, i.number)));
    }
    if found.len() != 1 {
        return Err(Error::new(format!("expected one SDK bulk interface, found {}", found.len())));
    }
    let (handle, interface) = found.pop().unwrap();
    handle.claim(interface)?;
    Ok((handle, Link::Bulk(interface)))
}
fn find_control(bus: &dyn Bus) -> Option<(Box<dyn Handle>, Link)> {
    for (id, name) in CONTROL_LINKS {
        for device in bus.devices().ok()?.into_iter().filter(|d| d.id() == (VENDOR, id) && d.product_index() != 0) {
            // the BootROM loader has the disk's ids: its product string is another one
            let Ok(handle) = device.open() else { continue };
            if bus::string(&*handle, device.product_index(), &mut None).is_ok_and(|product| product == name) {
                return Some((handle, Link::Control));
            }
        }
    }
    None
}

impl Client {
    pub fn connect(host: &Host) -> Result<Client> {
        let bus = (host.bus)()?;
        let (handle, link) = find_bulk(&*bus).or_else(|why| find_control(&*bus).ok_or(why))?;
        Ok(Client { handle, link, sequence: 0, _bus: bus })
    }
    pub fn is_disk(&self) -> bool {
        matches!(self.link, Link::Control)
    }

    fn exchange(&self, data: &[u8]) -> Result<Vec<u8>> {
        let (sent, reply): (usize, &dyn Fn() -> Result<Vec<u8>>) = match self.link {
            Link::Bulk(_) => (self.handle.bulk_out(1, data, TIMEOUT)?, &|| self.handle.bulk_in(0x81, HEADER + MOST, TIMEOUT)),
            Link::Control => (
                self.handle.control_out(0x40, VENDOR_REQUEST, 0, 0, data, TIMEOUT)?,
                &|| self.handle.control_in(0xc0, VENDOR_REQUEST, 0, 0, HEADER + MOST, TIMEOUT),
            ),
        };
        if sent != data.len() {
            return Err(Error::usb("short USB write"));
        }
        reply()
    }

    fn request(&mut self, operation: u8, space: u8, width: u8, address: u32, length: usize) -> Result<Vec<u8>> {
        self.request_with(operation, space, width, address, length, &[])
    }
    fn request_with(&mut self, operation: u8, space: u8, width: u8, address: u32, length: usize, data: &[u8]) -> Result<Vec<u8>> {
        self.sequence = self.sequence.wrapping_add(1);
        // magic, version, operation, space, width, sequence, address, length, status
        let mut frame = Vec::with_capacity(HEADER);
        frame.extend(b"APXD");
        frame.extend([1, operation, space, width]);
        for word in [self.sequence, address, length as u32, 0] {
            frame.extend(word.to_le_bytes());
        }
        frame.extend(data);
        let mut reply = self.exchange(&frame)?;
        if reply.len() < HEADER || reply[..5] != frame[..5] {
            return Err(Error::usb("not an APXD answer"));
        }
        let word = |at: usize| u32::from_le_bytes([reply[at], reply[at + 1], reply[at + 2], reply[at + 3]]);
        let (size, status) = (word(16) as usize, word(20));
        if size > MOST || reply.len() != HEADER + size {
            return Err(Error::usb("APXD response length mismatch"));
        }
        if reply[5..16] != frame[5..16] {
            return Err(Error::usb("APXD response does not match request"));
        }
        if status != 0 {
            return Err(Error::reply(format!("the image refused the request: status {status}")));
        }
        Ok(reply.split_off(HEADER))
    }
    fn json(&mut self, operation: u8) -> Result<Value> {
        let text = self.request(operation, MEMORY, 1, 0, 0)?;
        serde_json::from_slice(&text).map_err(|why| Error::usb(format!("the image's answer: {why}")))
    }

    pub fn info(&mut self) -> Result<Value> {
        let info = self.json(INFO)?;
        if info["protocol"] != 1 || info["max_payload"] != MOST {
            return Err(Error::usb("unsupported SDK capabilities"));
        }
        Ok(info)
    }
    fn read(&mut self, space: u8, address: u32, length: usize) -> Result<Vec<u8>> {
        let mut data = Vec::with_capacity(length);
        while data.len() < length {
            let count = (length - data.len()).min(MOST);
            let part = self.request(READ, space, 4, address + data.len() as u32, count)?;
            if part.len() != count {
                return Err(Error::usb("short APXD read"));
            }
            data.extend(part);
        }
        Ok(data)
    }
    pub fn memory(&mut self, address: u32, length: usize) -> Result<Vec<u8>> {
        self.read(MEMORY, address, length)
    }
    /// Whole words.
    pub fn write(&mut self, address: u32, data: &[u8]) -> Result<()> {
        // a request on endpoint 0 is 512 bytes at most
        let most = if self.is_disk() { 512 - HEADER } else { MOST };
        for (n, part) in data.chunks(most).enumerate() {
            self.request_with(WRITE, MEMORY, 4 | RAW, address + (n * most) as u32, part.len(), part)?;
        }
        Ok(())
    }
    /// Asks the program to stop everything but this link. Once it has: the memory that is free.
    pub fn make_way(&mut self) -> Result<Option<std::ops::Range<u32>>> {
        let answer = self.request(MAKE_WAY, MEMORY, 1, 0, 0)?;
        let word = |at: usize| answer.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        Ok(word(0).zip(word(4)).map(|(start, end)| start..end))
    }
    /// Ends the program, which has made way, and enters the code at `address`.
    pub fn jump(&mut self, address: u32) -> Result<()> {
        self.request(JUMP, MEMORY, 1, address, 0).map(drop)
    }
    fn logs(&mut self) -> Result<Vec<u8>> {
        self.request(LOG, MEMORY, 1, 0, MOST)
    }
    fn empty(&mut self, operation: u8, address: u32) -> Result<()> {
        if self.request(operation, MEMORY, 1, address, 0)?.is_empty() { Ok(()) } else { Err(Error::usb("unexpected payload")) }
    }
    /// Back to the BootROM's loader.
    pub fn bootrom(&mut self) -> Result<()> {
        self.empty(BOOTROM, 0)
    }
    pub fn reboot(&mut self) -> Result<()> {
        self.empty(SYSTEM, SYSTEM_REBOOT)
    }
}

fn irq(client: &mut Client) -> Result<String> {
    let mut read = |register| -> Result<u32> { Ok(u32::from_le_bytes(client.read(REGISTERS, register, 4)?.try_into().unwrap())) };
    let (route, enabled, pending, cpu) = (read(0x4804)?, read(0x4800)?, read(0x480c)?, read(0x18)?);
    let lines = |v: u32| {
        let set: Vec<String> = (0..32).filter(|n| v >> n & 1 != 0).map(|n| n.to_string()).collect();
        if set.is_empty() { "none".into() } else { set.join(", ") }
    };
    Ok(format!(
        "4804 = {route:08x}   lines routed to vector 0x50: {}\n4800 = {enabled:08x}   lines enabled: {}\n\
         480c = {pending:08x}   pending line for 0x50: {}, for 0x80: {} (above 29: none)\n\
         0018 = {cpu:08x}   bit 1 (vector 0x50) {}, bit 2 (vector 0x80) {}",
        lines(route), lines(enabled), pending & 31, pending >> 16 & 31, cpu >> 1 & 1, cpu >> 2 & 1
    ))
}

/// Lines of four little-endian 32-bit words, each line with its address.
fn words(address: u32, data: &[u8]) -> String {
    let line = |(n, line): (usize, &[u8])| {
        let words = line.chunks_exact(4).map(|w| format!(" {:08x}", u32::from_le_bytes([w[0], w[1], w[2], w[3]])));
        format!("{:08x}:{}\n", address as usize + 16 * n, words.collect::<String>())
    };
    data.chunks(16).enumerate().map(line).collect()
}

fn follow(host: &Host) -> Outcome {
    let until = Instant::now() + Duration::from_secs(60);
    let mut client = loop {
        match Client::connect(host) {
            Ok(client) => break client,
            Err(_) if signal::stopped() => return Ok(0),
            Err(_) if Instant::now() > until => return Err("no running image found in 60 s".into()),
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    };
    while !signal::stopped() {
        match client.logs() {
            Ok(text) if text.is_empty() => std::thread::sleep(Duration::from_millis(50)),
            Ok(text) => {
                let mut out = std::io::stdout();
                if out.write_all(&text).and_then(|_| out.flush()).is_err() {
                    break;
                }
            }
            Err(why) => {
                println!("\n[{}] the image stopped answering: {why}", time::stamp());
                break;
            }
        }
    }
    Ok(0)
}

fn keys(client: &mut Client, seconds: f64) -> Result<()> {
    let (start, mut last) = (Instant::now(), None::<(i64, Value, Value)>);
    let plain = |v: &Value| v.as_str().map_or(v.to_string(), String::from);
    while start.elapsed().as_secs_f64() < seconds && !signal::stopped() {
        let got = client.json(GPIO)?;
        let now = (got["adc"].as_i64().unwrap_or(0), got["state"].clone(), got["raw_state"].clone());
        if last.as_ref().is_none_or(|last| (now.0 - last.0).abs() > 12 || (&now.1, &now.2) != (&last.1, &last.2)) {
            println!("{} adc {} state {} raw {}", time::stamp(), now.0, plain(&now.1), plain(&now.2));
            last = Some(now);
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    Ok(())
}

/// ADDR and LENGTH in hex: multiples of 4, inside the RAM.
fn range(args: &[&str]) -> std::result::Result<(u32, usize), String> {
    let number = |text: &&str| u32::from_str_radix(text.trim_start_matches("0x"), 16).ok();
    let (Some(address), Some(length)) = (args.first().and_then(number), args.get(1).and_then(number)) else { return Err(USAGE.into()) };
    let end = address as u64 + length as u64;
    if address % 4 != 0 || length % 4 != 0 || length == 0 || address < 0x0200_0000 || end > 0x0240_0000 {
        return Err("read: multiples of 4, inside the RAM (2000000..2400000)".into());
    }
    Ok((address, length as usize))
}

pub fn main(host: &Host, args: &[String]) -> Outcome {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (what, rest) = args.split_first().map_or(("info", &[][..]), |(what, rest)| (*what, rest));
    // before opening the USB link: a mistake in the arguments must not touch the camera
    if !["info", "logs", "follow", "keys", "irq", "read", "reboot"].contains(&what) {
        return Err(USAGE.into());
    }
    let (address, length) = if what == "read" { range(rest)? } else { (0, 0) };
    let seconds: f64 = match rest.first() {
        Some(text) if what == "keys" => text.parse().map_err(|_| USAGE)?,
        _ => 30.0,
    };
    signal::catch(); // an answer left unread would confuse the next client
    if what == "follow" {
        return follow(host);
    }
    let work = || -> Result<()> {
        let mut client = Client::connect(host)?;
        match what {
            "info" => {
                let mut text = Vec::new();
                let format = serde_json::ser::PrettyFormatter::with_indent(b" ");
                let _ = client.info()?.serialize(&mut serde_json::Serializer::with_formatter(&mut text, format));
                println!("{}", String::from_utf8_lossy(&text));
            }
            "logs" => println!("{}", String::from_utf8_lossy(&client.logs()?)),
            "keys" => keys(&mut client, seconds)?,
            "irq" => println!("{}", irq(&mut client)?),
            "read" => {
                let data = client.read(MEMORY, address, length)?;
                if let Some(file) = rest.get(2) {
                    std::fs::write(file, &data).map_err(|why| Error::new(format!("{file}: {why}")))?;
                }
                print!("{}", words(address, &data));
            }
            _ => {
                client.reboot()?;
                println!("reboot requested");
            }
        }
        Ok(())
    };
    work().map(|_| 0).map_err(|why| why.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_and_words() {
        assert_eq!(range(&["2000000", "0x10"]), Ok((0x0200_0000, 16)));
        for bad in [&["2000000"][..], &["2000002", "4"], &["2000000", "0"], &["1fffffc", "4"], &["23ffffc", "8"], &["fffffffc", "8"], &["x", "4"]] {
            assert!(range(bad).is_err(), "{bad:?}");
        }
        assert_eq!(words(0x100, &(0..20).collect::<Vec<u8>>()), "00000100: 03020100 07060504 0b0a0908 0f0e0d0c\n00000110: 13121110\n");
    }
}
