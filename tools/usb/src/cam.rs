//! The camera in stock mode and in its BootROM loader, by SCSI commands. The device constants come from device/kdc_dump.py of
//! github.com/tbelbek/luxorparts-kdc030d-re.
use crate::Host;
use crate::broker::{Client, is_root};
use crate::error::{Error, Kind, Result};
use crate::scsi::{Backend, Direct, hex, unhex};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// The BootROM of this camera, identical to the published one of the JT5295.
pub static ROM: &[u8; 0x10000] = include_bytes!("../../../dumps/bootrom.bin");
pub const ROM_BASE: u32 = 0x0010_0000;
/// The BootROM's 0xCB memory helper.
const ROM_FN: u32 = 0x0010_2620;
/// The code 0xCB runs, checked before it is relied on.
const HELPER: [(u32, u32); 2] = [(0x2530, 0x2584), (0x2620, 0x265c)];
const NO_CALL: u32 = 0xffff_ffff;

const STOCK_DEVICE: &str = "120110010000004019028032000101020001";
const STOCK_CONFIG: &str = "0902200001010080320904040002080650000705810200020107050102000201";
const STOCK_SDK: &str = "20160418V1.000";
/// INQUIRY of an image of ours that keeps the card as a disk, under the loader's ids.
const DISK_IDENT: (&str, &str) = ("appotech", "cameracard");
const LOADER_INQUIRY: &str = "008002022c0000004275696c6457696e566964656f3035304c6f616465722020312e3030";
const LOADER_DEVICES: [&str; 2] = ["120100020000004008191933000101020001", "120110010000004008191933000101020001"];
const LOADER_CONFIGS: [&str; 2] = [
    "0902200001010080300904000002080650000705810240000007050102400000",
    "0902200001010080300904000002080650000705810200020007050102000200",
];

pub fn sha256(data: &[u8]) -> String {
    use sha2::Digest;
    hex(&sha2::Sha256::digest(data))
}

fn plain(text: &[u8]) -> String {
    String::from_utf8_lossy(text).to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// The 0xCB command: `argument` for the helper, `call` for the function it calls or NO_CALL.
fn helper(argument: u32, call: u32) -> [u8; 16] {
    let mut cdb = [0xff; 16];
    cdb[0] = 0xcb;
    for (at, word) in [(1, ROM_FN), (5, argument), (9, call)] {
        cdb[at..at + 4].copy_from_slice(&word.to_le_bytes());
    }
    cdb
}

pub struct Info {
    pub device: Vec<u8>,
    pub config: Vec<u8>,
    strings: Value,
}
impl Info {
    fn string(&self, index: u8) -> &str {
        self.strings[index.to_string()].as_str().unwrap_or("")
    }
}

pub struct Cam(Box<dyn Backend>);

impl Cam {
    /// Through the broker if it runs, straight to USB if this program runs as root.
    pub fn connect(host: &Host) -> std::result::Result<Cam, String> {
        if let Ok(broker) = Client::connect(&host.run.join("camusb.sock")) {
            return Ok(Cam(Box::new(broker)));
        }
        if is_root() {
            return Ok(Cam(Box::new(Direct::new((host.bus)().map_err(|e| e.to_string())?))));
        }
        let own = std::env::current_exe().map_or("vpc".into(), |p| p.display().to_string());
        Err(format!("The camera USB broker is not running. Start it in another terminal and leave it running:\n    sudo {own} broker"))
    }

    pub fn seen(&mut self) -> Result<Vec<String>> {
        let seen = self.0.call("seen", json!({}))?;
        Ok(seen.as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect())
    }
    pub fn select(&mut self, kind: &str) -> Result<bool> {
        Ok(self.0.call("select", json!({"kind": kind}))? == json!(true))
    }
    fn info(&mut self, strings: &[u8]) -> Result<Info> {
        let mut got = self.0.call("info", json!({"strings": strings}))?;
        let bytes = |name| unhex(got[name].as_str().unwrap_or(""));
        Ok(Info { device: bytes("device")?, config: bytes("config")?, strings: got["strings"].take() })
    }
    pub fn claim(&mut self) -> Result<()> {
        self.0.call("claim", json!({})).map(drop)
    }
    pub fn release(&mut self) {
        let _ = self.0.call("release", json!({}));
    }
    pub fn cmd(&mut self, cdb: &[u8], length: usize, timeout: u32) -> Result<Vec<u8>> {
        let data = self.0.call("cmd", json!({"cdb": hex(cdb), "length": length, "timeout": timeout}))?;
        unhex(data.as_str().unwrap_or(""))
    }
    fn cmd_out(&mut self, cdb: &[u8], data: &[u8]) -> Result<()> {
        self.0.call("cmd_out", json!({"cdb": hex(cdb), "data": hex(data), "timeout": 2000})).map(drop)
    }

    fn inquiry_raw(&mut self) -> Result<Vec<u8>> {
        self.cmd(&[0x12, 0, 0, 0, 0x24, 0], 36, 1500)
    }
    pub fn inquiry(&mut self) -> Result<(String, String)> {
        let raw = self.inquiry_raw()?;
        match (raw.get(8..16), raw.get(16..32)) {
            (Some(vendor), Some(product)) => Ok((plain(vendor), plain(product))),
            _ => Err(Error::reply("short INQUIRY")),
        }
    }

    pub fn read_once(&mut self, address: u32, length: usize) -> Result<Vec<u8>> {
        self.cmd(&helper(address, NO_CALL), length, 1500)
    }
    pub fn read(&mut self, address: u32, length: usize) -> Result<Vec<u8>> {
        let mut data = Vec::with_capacity(length);
        while data.len() < length {
            data.extend(self.read_once(address + data.len() as u32, (length - data.len()).min(0x1000))?);
        }
        Ok(data)
    }
    /// One command: 512 bytes at most.
    pub fn write_once(&mut self, address: u32, data: &[u8]) -> Result<()> {
        self.cmd_out(&helper(address, NO_CALL), data)
    }
    /// Calls code in the camera's memory with `argument`; what comes back is of no use, only its length counts.
    pub fn call(&mut self, entry: u32, argument: u32, length: usize, timeout: u32) -> Result<Vec<u8>> {
        self.cmd(&helper(argument, entry), length, timeout)
    }

    /// Find the camera in stock mode, check its descriptors, then take its interface.
    pub fn stock_session(&mut self) -> Result<()> {
        if !self.select("stock")? {
            let seen = self.seen()?;
            return Err(Error::new(format!("camera not found in stock USB mode with a card accepted (0219:3280); on the bus: {seen:?}")));
        }
        let info = self.info(&[3])?;
        if (hex(&info.device).as_str(), hex(&info.config).as_str(), info.string(3)) != (STOCK_DEVICE, STOCK_CONFIG, STOCK_SDK) {
            self.release();
            return Err(Error::new("stock USB descriptors differ from the reference SDK build"));
        }
        self.claim()?;
        let ident = self.inquiry()?;
        println!("stock camera found, INQUIRY {ident:?}");
        if (ident.0.as_str(), ident.1.as_str()) != ("buildwin", "mediaplayer") {
            self.release();
            return Err(Error::new("not a Buildwin Media-Player"));
        }
        Ok(())
    }

    /// The stock command 0xDA (reboot into the BootROM loader). The camera often goes before it answers.
    fn reboot_to_loader(&mut self) -> Result<()> {
        let mut cdb = [0xff; 16];
        cdb[0] = 0xda;
        match self.cmd(&cdb, 0, 1500) {
            Err(why) if why.kind == Kind::UsbError => println!("  no status reply to 0xDA ({why}), which is expected"),
            other => drop(other?),
        }
        self.release();
        Ok(())
    }

    /// From a stock session: 0xDA, wait for the BootROM loader, check it is the one we know.
    pub fn enter_loader(&mut self) -> Result<()> {
        println!("sending 0xDA (reboot into the BootROM loader)");
        self.reboot_to_loader()?;
        self.wait_loader(25)
    }

    /// If the camera is our disk, send it to the loader with the stock command 0xDA.
    pub fn from_disk(&mut self) -> Result<bool> {
        let mut look = || -> Result<bool> {
            if !self.select("loader")? {
                return Ok(false); // nothing to release; the disk has the loader's ids
            }
            self.claim()?;
            let ident = self.inquiry()?;
            let ours = is_disk(&ident);
            if !ours {
                self.release();
            }
            Ok(ours)
        };
        match look() {
            Ok(true) => {}
            Ok(false) => return Ok(false),
            Err(_) => {
                self.release();
                return Ok(false);
            }
        }
        println!("a camera that is a disk is there; sending 0xDA");
        self.reboot_to_loader()?;
        self.wait_loader(25)?;
        Ok(true)
    }

    /// Wait for the BootROM loader to appear, take it, and check it is the one we know.
    pub fn wait_loader(&mut self, seconds: u64) -> Result<()> {
        let start = Instant::now();
        let (mut last_seen, mut last_error) = (None, None);
        let ident = loop {
            let now = start.elapsed().as_secs_f64();
            if now > seconds as f64 {
                return Err(Error::new(format!("the loader did not become usable in {seconds} s")));
            }
            let seen = self.seen()?;
            if last_seen.as_ref() != Some(&seen) {
                println!("  {now:6.2}s on the bus: {}", if seen.is_empty() { "no camera".into() } else { seen.join(", ") });
                last_seen = Some(seen);
            }
            let mut look = || -> Result<Option<(String, String)>> {
                if !self.select("loader")? {
                    return Ok(None);
                }
                self.claim()?;
                let ident = self.inquiry()?;
                if is_disk(&ident) {
                    self.release(); // an image of ours that has not left the bus yet
                    return Ok(None);
                }
                Ok(Some(ident))
            };
            match look() {
                Ok(Some(ident)) => {
                    println!("  {now:6.2}s loader answered INQUIRY {ident:?}");
                    break ident;
                }
                Ok(None) => {}
                // also "no mass-storage interface": an image leaving has the loader's USB id
                Err(why) => {
                    if last_error.as_ref() != Some(&why) {
                        println!("  {now:6.2}s loader present but not usable yet: {why:?}");
                        last_error = Some(why);
                    }
                    self.release();
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let info = self.info(&[1, 2])?;
        let raw = hex(&self.inquiry_raw()?);
        let (device, config, mut names) = (hex(&info.device), hex(&info.config), [info.string(1), info.string(2)]);
        println!("loader: {:?} {:?}", names[0], names[1]);
        names.sort();
        let known = (ident.0.as_str(), ident.1.as_str()) == ("buildwin", "video050loader")
            && raw == LOADER_INQUIRY
            && LOADER_DEVICES.contains(&device.as_str())
            && LOADER_CONFIGS.contains(&config.as_str())
            && names == ["BLDR v1.00", "BUILDWIN"];
        if !known {
            self.release();
            return Err(Error::new(format!(
                "loader fingerprint differs from the reference BootROMs; stopped before any memory command\n  \
                 ident {ident:?} inquiry {raw} device {device} config {config}"
            )));
        }
        for (from, to) in [(0, 16)].into_iter().chain(HELPER) {
            if self.read_once(ROM_BASE + from, (to - from) as usize)? != ROM[from as usize..to as usize] {
                self.release();
                return Err(Error::new(format!("BootROM bytes at 0x{:x} differ from the JT5295 reference", ROM_BASE + from)));
            }
        }
        Ok(())
    }
}
fn is_disk(ident: &(String, String)) -> bool {
    (ident.0.as_str(), ident.1.as_str()) == DISK_IDENT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reference_and_the_command() {
        assert_eq!(sha256(ROM), "f5b68ff45bff5f4f21c49008ed0a4bcbab01f2a2cb5aeff8f832ee41be460e39");
        assert_eq!(hex(&helper(0x0200_0000, NO_CALL)), "cb2026100000000002ffffffffffffff");
        assert_eq!(plain(b"Build-Win "), "buildwin");
    }
}
