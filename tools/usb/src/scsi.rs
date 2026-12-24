//! The part that needs root: the seven operations on libusb. Arguments and results are JSON values, bytes travel as hex.
use crate::bus::{self, Bus, Device, Handle};
use crate::error::{Error, Result};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

pub const STOCK: (u16, u16) = (0x0219, 0x3280);
pub const LOADER: (u16, u16) = (0x1908, 0x3319);
const VENDORS: [u16; 2] = [0x0219, 0x1908];

/// Whoever carries out the operations: this process, or the broker.
pub trait Backend {
    fn call(&mut self, op: &str, args: Value) -> Result<Value>;
}

pub fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}
pub fn unhex(text: &str) -> Result<Vec<u8>> {
    let bad = || Error::new("not hexadecimal bytes");
    if !text.is_ascii() || text.len() % 2 != 0 {
        return Err(bad());
    }
    let digit = |c: u8| (c as char).to_digit(16).map(|d| d as u8).ok_or_else(bad);
    text.as_bytes().chunks(2).map(|p| Ok(digit(p[0])? << 4 | digit(p[1])?)).collect()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Select {
    kind: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Info {
    #[serde(default)]
    strings: Vec<u8>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cmd {
    cdb: String,
    #[serde(default)]
    length: usize,
    #[serde(default = "cmd_timeout")]
    timeout: u32,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CmdOut {
    cdb: String,
    data: String,
    #[serde(default = "cmd_out_timeout")]
    timeout: u32,
}
fn cmd_timeout() -> u32 {
    1500
}
fn cmd_out_timeout() -> u32 {
    2000
}

struct Claimed {
    interface: u8,
    input: u8,
    output: u8,
}

pub struct Direct {
    bus: Box<dyn Bus>,
    // The handle closes before the device goes.
    handle: Option<Box<dyn Handle>>,
    device: Option<Box<dyn Device>>,
    claimed: Option<Claimed>,
    tag: u32,
}

impl Backend for Direct {
    fn call(&mut self, op: &str, args: Value) -> Result<Value> {
        fn parse<T: DeserializeOwned>(op: &str, args: Value) -> Result<T> {
            serde_json::from_value(args).map_err(|why| Error::new(format!("bad request for {op}: {why}")))
        }
        match op {
            "seen" => parse::<Nothing>(op, args).and_then(|_| self.seen()),
            "select" => parse(op, args).and_then(|a| self.select(a)),
            "info" => parse(op, args).and_then(|a| self.info(a)),
            "claim" => parse::<Nothing>(op, args).and_then(|_| self.claim()),
            "cmd" => parse(op, args).and_then(|a| self.cmd(a)),
            "cmd_out" => parse(op, args).and_then(|a| self.cmd_out(a)),
            "release" => parse::<Nothing>(op, args).map(|_| self.release()),
            _ => Err(Error::new(format!("unknown operation {op:?}"))),
        }
    }
}

impl Direct {
    pub fn new(bus: Box<dyn Bus>) -> Direct {
        Direct { bus, handle: None, device: None, claimed: None, tag: 0x4b44_0000 }
    }

    fn seen(&mut self) -> Result<Value> {
        let devices = self.bus.devices()?;
        let mut ids: Vec<String> =
            devices.iter().map(|d| d.id()).filter(|id| VENDORS.contains(&id.0)).map(|(v, p)| format!("{v:04x}:{p:04x}")).collect();
        ids.sort();
        Ok(json!(ids))
    }

    fn select(&mut self, args: Select) -> Result<Value> {
        self.release();
        let id = match args.kind.as_str() {
            "stock" => STOCK,
            "loader" => LOADER,
            other => return Err(Error::new(format!("unknown device kind {other:?}"))),
        };
        let mut found: Vec<_> = self.bus.devices()?.into_iter().filter(|d| d.id() == id).collect();
        if found.len() > 1 {
            return Err(Error::new("more than one camera connected"));
        }
        self.device = found.pop();
        Ok(json!(self.device.is_some()))
    }

    /// The selected device, opened if it is not yet.
    fn open(&mut self) -> Result<(&dyn Device, &dyn Handle)> {
        let device = self.device.as_deref().ok_or_else(|| Error::new("no device selected"))?;
        if self.handle.is_none() {
            self.handle = Some(device.open()?);
        }
        Ok((device, self.handle.as_deref().unwrap()))
    }

    fn info(&mut self, args: Info) -> Result<Value> {
        let (_, handle) = self.open()?;
        let device = bus::descriptor(handle, 1, 0, 0, 18)?;
        let start = bus::descriptor(handle, 2, 0, 0, 9)?;
        let total = start.get(2..4).map(|n| u16::from_le_bytes([n[0], n[1]])).ok_or_else(|| Error::usb("short configuration descriptor"))?;
        let config = bus::descriptor(handle, 2, 0, 0, total as usize)?;
        // Only the strings asked for: the BootROM loader stopped answering after a request for one it lacks.
        if args.strings.iter().any(|n| !(1..=3).contains(n)) {
            return Err(Error::new("bad request for info: string index"));
        }
        let (mut texts, mut language) = (Map::new(), None);
        for index in args.strings {
            texts.insert(index.to_string(), json!(bus::string(handle, index, &mut language)?));
        }
        Ok(json!({"device": hex(&device), "config": hex(&config), "strings": texts}))
    }

    fn claim(&mut self) -> Result<Value> {
        let taken = self.open().and_then(|(device, handle)| {
            let interfaces = device.interfaces(handle.configuration()?)?;
            let disk = interfaces.iter().find(|i| i.class.0 == 8).filter(|i| i.class == (8, 6, 0x50));
            let disk = disk.ok_or_else(|| Error::new("no SCSI mass-storage interface"))?;
            let bulk = |input: u8| disk.endpoints.iter().find(|e| e.attributes & 3 == 2 && e.address & 0x80 == input).map(|e| e.address);
            let (Some(input), Some(output)) = (bulk(0x80), bulk(0)) else {
                return Err(Error::new("the mass-storage interface lacks an endpoint"));
            };
            if handle.kernel_driver_active(disk.number)? {
                handle.detach_kernel_driver(disk.number)?;
            }
            handle.claim(disk.number)?;
            Ok(Claimed { interface: disk.number, input, output })
        });
        match taken {
            Ok(claimed) => {
                self.claimed = Some(claimed);
                Ok(json!(true))
            }
            Err(why) => {
                (self.claimed, self.handle) = (None, None);
                Err(why)
            }
        }
    }

    fn disk(&self) -> Result<(&dyn Handle, &Claimed)> {
        self.handle.as_deref().zip(self.claimed.as_ref()).ok_or_else(|| Error::new("no device claimed"))
    }

    fn command_block(&mut self, cdb: &str, length: usize, input: bool, timeout: u32) -> Result<()> {
        self.disk()?;
        let cdb = unhex(cdb)?;
        if !(1..=16).contains(&cdb.len()) || length > 0x10000 || !(1..=60000).contains(&timeout) {
            return Err(Error::new("bad request: command, length or timeout out of range"));
        }
        self.tag = self.tag.wrapping_add(1);
        let mut block = Vec::with_capacity(31);
        block.extend(b"USBC");
        block.extend(self.tag.to_le_bytes());
        block.extend((length as u32).to_le_bytes());
        block.extend([if input { 0x80 } else { 0 }, 0, cdb.len() as u8]);
        block.extend(&cdb);
        block.resize(31, 0);
        let (handle, disk) = self.disk()?;
        if handle.bulk_out(disk.output, &block, timeout)? != 31 {
            return Err(Error::reply("short command block"));
        }
        Ok(())
    }

    fn status(&self, timeout: u32) -> Result<()> {
        let (handle, disk) = self.disk()?;
        let status = handle.bulk_in(disk.input, 13, timeout)?;
        let mut good = [0; 13];
        good[..4].copy_from_slice(b"USBS");
        good[4..8].copy_from_slice(&self.tag.to_le_bytes());
        if status != good {
            return Err(Error::reply(format!("bad status {}", hex(&status))));
        }
        Ok(())
    }

    fn cmd(&mut self, Cmd { cdb, length, timeout }: Cmd) -> Result<Value> {
        self.command_block(&cdb, length, length > 0, timeout)?;
        let (handle, disk) = self.disk()?;
        let data = if length > 0 { handle.bulk_in(disk.input, length, timeout)? } else { Vec::new() };
        self.status(timeout)?;
        if data.len() != length {
            return Err(Error::reply(format!("short data {}/{length}", data.len())));
        }
        Ok(json!(hex(&data)))
    }

    fn cmd_out(&mut self, CmdOut { cdb, data, timeout }: CmdOut) -> Result<Value> {
        let data = unhex(&data)?;
        self.command_block(&cdb, data.len(), false, timeout)?;
        let (handle, disk) = self.disk()?;
        if handle.bulk_out(disk.output, &data, timeout)? != data.len() {
            return Err(Error::reply("short data out"));
        }
        self.status(timeout)?;
        Ok(json!(true))
    }

    pub fn release(&mut self) -> Value {
        if let Ok((handle, disk)) = self.disk() {
            let _ = handle.release(disk.interface);
        }
        (self.claimed, self.handle, self.device) = (None, None, None);
        json!(true)
    }
}
impl Drop for Direct {
    fn drop(&mut self) {
        self.release();
    }
}
