//! A made-up camera at the level of libusb's calls: stock mode, BootROM loader, and an image of ours with its debug link or as a disk.
//! It writes down every call. `serve` gives it to the Python tools too (tests/python/shim.py).
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::sync::{Arc, Mutex};
use vpc_usb::bus::{Bus, Device, Endpoint, Handle, Interface};
use vpc_usb::cam::ROM;
use vpc_usb::error::{Error, Result};
use vpc_usb::scsi::{hex, unhex};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Stock,
    Loader,
    Image,
    Disk,
    OtherBoard,
}
struct Form {
    device: &'static str,
    config: &'static str,
    strings: &'static [(u8, &'static str)],
    inquiry: &'static str,
}
fn form(mode: Mode) -> Form {
    match mode {
        Mode::Stock => Form {
            device: "120110010000004019028032000101020001",
            config: "0902200001010080320904040002080650000705810200020107050102000201",
            strings: &[(3, "20160418V1.000")],
            inquiry: "008002022c0000004275696c6457696e4d656469612d506c6179657200000000312e3030",
        },
        Mode::Loader => Form {
            device: "120110010000004008191933000101020001",
            config: "0902200001010080300904000002080650000705810200020007050102000200",
            strings: &[(1, "BUILDWIN"), (2, "BLDR v1.00")],
            inquiry: "008002022c0000004275696c6457696e566964656f3035304c6f616465722020312e3030",
        },
        Mode::Image | Mode::OtherBoard => Form {
            device: "120100020000004008191933000101020001",
            config: "0902200001010080320904000002ff0000000705010240000007058102400000",
            strings: &[(1, "JT5295"), (2, "JT5295 SDK Debug")],
            inquiry: "",
        },
        Mode::Disk => Form {
            device: "120100020000004008191933000101020001",
            config: "0902200001010080320904000002080650000705010200020007058102000200",
            strings: &[(1, "JT5295"), (2, "JT5295 SDK Mass Storage")],
            inquiry: "008002021f0000004170706f5465636843616d65726120636172642020202020312e3030",
        },
    }
}
fn bytes(text: &str) -> Vec<u8> {
    unhex(&text.replace(' ', "")).unwrap()
}
fn interfaces(config: &[u8]) -> Vec<Interface> {
    let (mut found, mut at) = (Vec::<Interface>::new(), 0);
    while at < config.len() {
        let d = &config[at..at + config[at] as usize];
        match d[1] {
            4 => found.push(Interface { number: d[2], class: (d[5], d[6], d[7]), endpoints: Vec::new() }),
            5 => found.last_mut().unwrap().endpoints.push(Endpoint { address: d[2], attributes: d[3] }),
            _ => {}
        }
        at += d.len();
    }
    found
}

pub struct Camera {
    /// None while it is off the bus: `next` comes after so many looks at the bus.
    mode: Option<Mode>,
    next: (u32, Mode),
    /// The mode's number, which open handles belong to.
    generation: u32,
    /// Claims to refuse before one is good, as when a device has just appeared.
    refusals: u32,
    driver: bool,
    memory: HashMap<u32, u8>,
    pub flash: Vec<u8>,
    handles: HashMap<u32, (u32, Option<u8>)>,
    opened: u32,
    /// The handles that have claimed an interface at some time.
    claimed: HashSet<u32>,
    tag: u32,
    /// Answers waiting to be read, and where the data of a write goes.
    answers: VecDeque<Vec<u8>>,
    writing: Option<(u32, usize)>,
    control: Vec<u8>,
    said: bool,
    /// In a command that is left out of the record.
    quiet: bool,
    pub started: Option<u32>,
    pub log: Vec<String>,
}
type Call = std::result::Result<Value, String>;

fn crc(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |crc, &b| (0..8).fold(crc ^ b as u32, |c, _| if c & 1 != 0 { 0xedb8_8320 ^ c >> 1 } else { c >> 1 }))
}
fn word(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(data[at..at + 4].try_into().unwrap())
}
/// The place of the flash reader's code, which is not the same in Python's tool and in ours: kept out of the record.
fn is_reader_code(address: u32) -> bool {
    (0x2000..0x3000).contains(&address)
}

impl Camera {
    pub fn new(mode: Mode) -> Camera {
        Camera {
            mode: Some(mode), next: (0, mode), generation: 1, refusals: 0, driver: true, memory: HashMap::new(),
            flash: (0..0x20_0000u32).map(|n| (n ^ n >> 8 ^ n >> 13) as u8).collect(),
            handles: HashMap::new(), opened: 0, claimed: HashSet::new(), tag: 0, answers: VecDeque::new(), writing: None, control: Vec::new(), said: false, quiet: false,
            started: None, log: Vec::new(),
        }
    }
    fn leave(&mut self, looks: u32, next: Mode) {
        (self.mode, self.next) = (None, (looks, next));
        self.answers.clear();
    }
    fn byte(&self, address: u32) -> u8 {
        match address {
            0x10_0000..0x11_0000 => ROM[(address - 0x10_0000) as usize],
            _ => *self.memory.get(&address).unwrap_or(&((address >> 3) as u8)),
        }
    }
    fn bytes(&self, address: u32, length: usize) -> Vec<u8> {
        (address..address + length as u32).map(|a| self.byte(a)).collect()
    }
    fn store(&mut self, address: u32, data: &[u8]) {
        let end = address + data.len() as u32;
        assert!(address >= 0x0200_0000 && end <= 0x0240_0000 || address >= 0x2000 && end <= 0x3800, "write at {address:x}");
        self.memory.extend((address..).zip(data.iter().copied()));
    }

    fn devices(&mut self) -> Value {
        self.log.push("list".into());
        if self.mode.is_none() {
            self.next.0 -= 1;
            if self.next.0 == 0 {
                self.mode = Some(self.next.1);
                self.generation += 1;
                (self.driver, self.refusals) = (true, if self.next.1 == Mode::Loader { 2 } else { 0 });
            }
        }
        // a device that is not the camera, which nobody must open
        let mut all = vec![json!({"generation": 0, "vid": 0x05ac, "pid": 0x1234, "product": 0, "interfaces": []})];
        if let Some(mode) = self.mode {
            let form = form(mode);
            let device = bytes(form.device);
            let interfaces: Vec<Value> = interfaces(&bytes(form.config)).iter().map(|i| {
                let ends: Vec<_> = i.endpoints.iter().map(|e| (e.address, e.attributes)).collect();
                json!({"number": i.number, "class": i.class, "endpoints": ends})
            }).collect();
            all.push(json!({"generation": self.generation, "vid": u16::from_le_bytes([device[8], device[9]]),
                "pid": u16::from_le_bytes([device[10], device[11]]), "product": device[15], "interfaces": interfaces}));
        }
        json!(all)
    }

    /// One command block: its answers are queued.
    fn command(&mut self, block: &[u8]) {
        assert_eq!((block.len(), &block[..4], block[13], block[14]), (31, &b"USBC"[..], 0, if block[15] == 0xcb || block[15] == 0xda { 16 } else { 6 }));
        let (tag, length, cdb) = (word(block, 4), word(block, 8) as usize, &block[15..31]);
        assert!(self.tag == 0 || tag == self.tag + 1, "tags must rise by one");
        self.tag = tag;
        assert!(self.answers.is_empty() && self.writing.is_none(), "a command before the end of the one before");
        let good = [&b"USBS"[..], &tag.to_le_bytes(), &[0; 5]].concat();
        let mode = self.mode.unwrap();
        match cdb[0] {
            0x12 => self.answers.extend([bytes(form(mode).inquiry), good]),
            0xda => self.leave(5, Mode::Loader),
            0xcb => {
                assert_eq!((mode, word(cdb, 1), &cdb[13..]), (Mode::Loader, 0x10_2620, &[0xff; 3][..]));
                let (argument, call) = (word(cdb, 5), word(cdb, 9));
                match call {
                    0xffff_ffff if block[12] == 0x80 => self.answers.extend([self.bytes(argument, length), good]),
                    0xffff_ffff => {
                        assert!(length <= 512);
                        self.writing = Some((argument, length));
                        self.answers.push_back(good);
                    }
                    0x2000 => {
                        self.read_flash(argument);
                        self.answers.extend([vec![0; length], good]);
                    }
                    _ => {
                        self.started = Some(call);
                        self.leave(3, Mode::Image);
                    }
                }
            }
            other => panic!("command {other:02x}"),
        }
    }
    /// What the flash reader does, by its request.
    fn read_flash(&mut self, request: u32) {
        let words: Vec<u32> = self.bytes(request, 28).chunks(4).map(|w| word(w, 0)).collect();
        assert_eq!((words[0], words[5]), (0x5258_5041, 1));
        let data = match words[2] {
            0 => vec![0x5e, 0x40, 0x15],
            1 => self.flash[words[3] as usize..][..words[4] as usize].to_vec(),
            other => panic!("flash request {other}"),
        };
        self.store(request + 28, &data);
        self.store(request + 20, &[0; 4]);
    }
    /// One debug request; the answer.
    fn debug(&mut self, frame: &[u8]) -> Vec<u8> {
        assert_eq!(&frame[..5], b"APXD\x01");
        if frame[5] == 16 {
            // a program from before that request: "unsupported"
            return [&frame[..16], &[0; 4], &3u32.to_le_bytes()].concat();
        }
        assert_eq!(frame.len(), 24);
        let (address, length) = (word(frame, 12), word(frame, 16) as usize);
        let board = if self.mode == Some(Mode::OtherBoard) { "silvergear" } else { "vision-211646" };
        let data = match frame[5] {
            0 => format!(r#"{{"protocol":1,"max_payload":4096,"board":"{board}","build_id":"abc","cpu_hz_estimate":144000000,"x":[1.5,null]}}"#).into(),
            1 if frame[6] == 2 => (address * 0x10001).to_le_bytes().to_vec(),
            1 => self.bytes(address, length),
            3 => {
                self.leave(4, Mode::Loader);
                Vec::new()
            }
            4 if !std::mem::replace(&mut self.said, true) => b"hello\nworld\n".to_vec(),
            4 => Vec::new(),
            6 => br#"{"adc":1023,"state":0,"raw_state":0}"#.to_vec(),
            7 if address == 4 => Vec::new(),
            other => panic!("debug request {other}"),
        };
        [&frame[..16], &(data.len() as u32).to_le_bytes(), &[0; 4], &data].concat()
    }

    /// A call on a device or an open handle.
    fn call(&mut self, op: &str, a: &Value) -> Call {
        let number = |name: &str| a[name].as_u64().unwrap_or_else(|| panic!("{op} without {name}")) as usize;
        let data = || bytes(a["data"].as_str().unwrap());
        if op == "list" {
            return Ok(self.devices());
        }
        if op == "open" {
            self.log.push("open".into());
            assert_ne!(number("generation"), 0, "opened a device that is not the camera");
            if self.mode.is_none() || number("generation") != self.generation as usize {
                return Err("no such device".into());
            }
            self.opened += 1;
            self.handles.insert(self.opened, (self.generation, None));
            return Ok(json!(self.opened));
        }
        let handle = number("handle") as u32;
        let (generation, claimed) = self.handles[&handle];
        if op == "close" {
            // Python closes a device it only looked at when it collects its garbage: not a call to compare
            if self.claimed.remove(&handle) {
                self.log.push("close".into());
            }
            self.handles.remove(&handle);
            return Ok(json!(null));
        }
        let timeout = a["timeout"].as_u64().unwrap_or(0);
        let line = match op {
            "bulk_out" if self.writing.is_none() && data().starts_with(b"USBC") => {
                let block = data();
                let (address, call) = (word(&block, 20), word(&block, 24));
                self.quiet = block[15] == 0xcb && call == !0 && is_reader_code(address);
                format!("command {} length {} flags {:02x}, {timeout} ms", hex(&block[15..]), word(&block, 8), block[12])
            }
            "bulk_out" | "control_out" => {
                let data = data();
                format!("{op} {} {} bytes {}.. crc {:08x}, {timeout} ms", a["endpoint"], data.len(), hex(&data[..data.len().min(24)]), crc(&data))
            }
            "bulk_in" => format!("{op} {} {} bytes, {timeout} ms", a["endpoint"], a["length"]),
            "control_in" => format!("{op} {} {} {} {} {} bytes, {timeout} ms", a["kind"], a["request"], a["value"], a["index"], a["length"]),
            _ => format!("{op} {}", a["interface"]),
        };
        if !self.quiet {
            self.log.push(line);
        }
        if op == "bulk_in" && self.answers.len() < 2 {
            self.quiet = false; // the status, which ends the command
        }
        let Some(mode) = self.mode.filter(|_| generation == self.generation) else { return Err("the device is gone".into()) };
        let form = form(mode);
        if op.starts_with("bulk") {
            assert!(claimed.is_some(), "a transfer on an interface that is not claimed");
        }
        Ok(match op {
            "configuration" => json!(1),
            "kernel_driver_active" => json!(self.driver && mode != Mode::Image),
            "detach_kernel_driver" => {
                self.driver = false;
                json!(null)
            }
            "claim" => {
                if self.refusals > 0 {
                    self.refusals -= 1;
                    return Err("access denied".into());
                }
                assert!(!self.driver || mode == Mode::Image || mode == Mode::OtherBoard, "claimed under the kernel's driver");
                self.handles.get_mut(&handle).unwrap().1 = Some(number("interface") as u8);
                self.claimed.insert(handle);
                json!(null)
            }
            "release" => {
                self.handles.get_mut(&handle).unwrap().1 = None;
                json!(null)
            }
            "control_in" if number("kind") == 0xc0 => {
                assert_eq!((mode, number("request")), (Mode::Disk, 0xa0));
                json!(hex(&std::mem::take(&mut self.control)))
            }
            "control_in" => {
                assert_eq!((number("kind"), number("request")), (0x80, 6));
                let index = number("value") as u8;
                let mut got = match number("value") >> 8 {
                    1 => bytes(form.device),
                    2 => bytes(form.config),
                    _ if index == 0 => vec![4, 3, 9, 4],
                    _ => {
                        // the BootROM's loader stops answering after a request for a string it lacks
                        let text = form.strings.iter().find(|s| s.0 == index).expect("a string the device lacks").1;
                        let units: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
                        [&[units.len() as u8 + 2, 3][..], &units].concat()
                    }
                };
                got.truncate(number("length"));
                json!(hex(&got))
            }
            "control_out" => {
                assert_eq!((mode, number("kind"), number("request")), (Mode::Disk, 0x40, 0xa0));
                let data = data();
                let generation = self.generation;
                self.control = self.debug(&data);
                if self.mode.is_none() {
                    assert_eq!(generation, self.generation);
                }
                json!(data.len())
            }
            "bulk_out" => {
                let data = data();
                if form.inquiry.is_empty() {
                    let answer = self.debug(&data);
                    if self.mode.is_some() {
                        self.answers.push_back(answer);
                    }
                } else if let Some((address, length)) = self.writing.take() {
                    assert_eq!(data.len(), length);
                    self.store(address, &data);
                } else {
                    self.command(&data);
                }
                json!(data.len())
            }
            "bulk_in" => {
                let data = self.answers.pop_front().expect("nothing to read");
                assert!(data.len() <= number("length"), "overflow");
                json!(hex(&data))
            }
            other => panic!("{other}"),
        })
    }
}

#[derive(Clone)]
pub struct Shared(pub Arc<Mutex<Camera>>);
impl Shared {
    pub fn new(mode: Mode) -> Shared {
        Shared(Arc::new(Mutex::new(Camera::new(mode))))
    }
    fn call(&self, op: &str, args: Value) -> Result<Value> {
        self.0.lock().unwrap().call(op, &args).map_err(Error::usb)
    }
    /// The same camera for another process: one JSON array [op, args] a line, answered by {"ok": ...} or {"error": ...}.
    #[allow(dead_code)]
    pub fn serve(&self, path: &Path) {
        let (listener, camera) = (UnixListener::bind(path).unwrap(), self.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let (stream, camera) = (stream.unwrap(), camera.clone());
                std::thread::spawn(move || {
                    for line in BufReader::new(stream.try_clone().unwrap()).lines() {
                        let request: Value = serde_json::from_str(&line.unwrap()).unwrap();
                        let reply = match camera.call(request[0].as_str().unwrap(), request[1].clone()) {
                            Ok(value) => json!({"ok": value}),
                            Err(why) => json!({"error": why.message}),
                        };
                        if (&stream).write_all(format!("{reply}\n").as_bytes()).is_err() {
                            break;
                        }
                    }
                });
            }
        });
    }
}
struct FakeDevice(Shared, Value);
struct FakeHandle(Shared, Value);

impl Bus for Shared {
    fn devices(&self) -> Result<Vec<Box<dyn Device>>> {
        let all = self.call("list", json!({}))?;
        Ok(all.as_array().unwrap().iter().map(|d| Box::new(FakeDevice(self.clone(), d.clone())) as Box<dyn Device>).collect())
    }
}
impl Device for FakeDevice {
    fn id(&self) -> (u16, u16) {
        (self.1["vid"].as_u64().unwrap() as u16, self.1["pid"].as_u64().unwrap() as u16)
    }
    fn product_index(&self) -> u8 {
        self.1["product"].as_u64().unwrap() as u8
    }
    fn interfaces(&self, configuration: u8) -> Result<Vec<Interface>> {
        assert_eq!(configuration, 1);
        let n = |v: &Value| v.as_u64().unwrap() as u8;
        let ends = |i: &Value| i["endpoints"].as_array().unwrap().iter().map(|e| Endpoint { address: n(&e[0]), attributes: n(&e[1]) }).collect();
        let one = |i: &Value| Interface { number: n(&i["number"]), class: (n(&i["class"][0]), n(&i["class"][1]), n(&i["class"][2])), endpoints: ends(i) };
        Ok(self.1["interfaces"].as_array().unwrap().iter().map(one).collect())
    }
    fn open(&self) -> Result<Box<dyn Handle>> {
        let handle = self.0.call("open", json!({"generation": self.1["generation"]}))?;
        Ok(Box::new(FakeHandle(self.0.clone(), handle)))
    }
}
impl FakeHandle {
    fn call(&self, op: &str, mut args: Value) -> Result<Value> {
        args["handle"] = self.1.clone();
        self.0.call(op, args)
    }
}
impl Drop for FakeHandle {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = self.call("close", json!({}));
        }
    }
}
impl Handle for FakeHandle {
    fn configuration(&self) -> Result<u8> {
        Ok(self.call("configuration", json!({}))?.as_u64().unwrap() as u8)
    }
    fn kernel_driver_active(&self, interface: u8) -> Result<bool> {
        Ok(self.call("kernel_driver_active", json!({"interface": interface}))? == json!(true))
    }
    fn detach_kernel_driver(&self, interface: u8) -> Result<()> {
        self.call("detach_kernel_driver", json!({"interface": interface})).map(drop)
    }
    fn claim(&self, interface: u8) -> Result<()> {
        self.call("claim", json!({"interface": interface})).map(drop)
    }
    fn release(&self, interface: u8) -> Result<()> {
        self.call("release", json!({"interface": interface})).map(drop)
    }
    fn control_in(&self, kind: u8, request: u8, value: u16, index: u16, length: usize, timeout: u32) -> Result<Vec<u8>> {
        let args = json!({"kind": kind, "request": request, "value": value, "index": index, "length": length, "timeout": timeout});
        unhex(self.call("control_in", args)?.as_str().unwrap())
    }
    fn control_out(&self, kind: u8, request: u8, value: u16, index: u16, data: &[u8], timeout: u32) -> Result<usize> {
        let args = json!({"kind": kind, "request": request, "value": value, "index": index, "data": hex(data), "timeout": timeout});
        Ok(self.call("control_out", args)?.as_u64().unwrap() as usize)
    }
    fn bulk_in(&self, endpoint: u8, length: usize, timeout: u32) -> Result<Vec<u8>> {
        unhex(self.call("bulk_in", json!({"endpoint": endpoint, "length": length, "timeout": timeout}))?.as_str().unwrap())
    }
    fn bulk_out(&self, endpoint: u8, data: &[u8], timeout: u32) -> Result<usize> {
        let args = json!({"endpoint": endpoint, "data": hex(data), "timeout": timeout});
        Ok(self.call("bulk_out", args)?.as_u64().unwrap() as usize)
    }
}
