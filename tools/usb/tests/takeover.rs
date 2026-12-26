//! `launch` through the program that is running, on real programs in the emulator: vpcemu --usb-pipe passes the debug link's requests on endpoint 0. Its answers are
//! those of the programs themselves; that the camera's USB controller carries them so is not shown here.
//! It needs emu/target/release/vpcemu (`cargo build --release` in emu/).
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use vpc_usb::bus::{Bus, Device, Handle, Interface};
use vpc_usb::error::{Error, Result};
use vpc_usb::{Host, launch, program};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

struct Emulator {
    child: Child,
    requests: ChildStdin,
    answers: Receiver<Vec<u8>>,
    last: Vec<u8>,
}
impl Drop for Emulator {
    fn drop(&mut self) {
        let _ = self.child.kill(); // our own child
        let _ = self.child.wait();
    }
}
#[derive(Clone)]
struct Camera(Arc<Mutex<Emulator>>);

impl Camera {
    fn start(program: &str, folder: &Path, more: &[String]) -> Camera {
        std::fs::create_dir_all(folder).unwrap();
        let mut child = Command::new(format!("{ROOT}/emu/target/release/vpcemu"))
            .arg(Path::new(ROOT).join(program))
            .args(["--usb", folder.join("usb").to_str().unwrap(), "--usb-reader", "--usb-pipe", "--seconds", "0"])
            .args(more)
            // the caches hold their contents, as on the camera: code that was changed but not taken in again is run as it was
            .env("VPCEMU_CACHE_CONTENTS", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(std::fs::File::create(folder.join("log.txt")).unwrap())
            .spawn()
            .expect("the emulator, built");
        let (send, answers) = channel();
        let out = BufReader::new(child.stdout.take().unwrap());
        std::thread::spawn(move || {
            for line in out.lines().map_while(std::result::Result::ok) {
                if let Some(hex) = line.strip_prefix("@R ") {
                    let _ = send.send((0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect());
                }
            }
        });
        let requests = child.stdin.take().unwrap();
        Camera(Arc::new(Mutex::new(Emulator { child, requests, answers, last: Vec::new() })))
    }
}
/// As a disk, which has the debug link's requests on endpoint 0 only.
impl Bus for Camera {
    fn devices(&self) -> Result<Vec<Box<dyn Device>>> {
        Ok(vec![Box::new(self.clone())])
    }
}
impl Device for Camera {
    fn id(&self) -> (u16, u16) {
        (0x1908, 0x3318)
    }
    fn product_index(&self) -> u8 {
        2
    }
    fn interfaces(&self, _: u8) -> Result<Vec<Interface>> {
        Ok(Vec::new())
    }
    fn open(&self) -> Result<Box<dyn Handle>> {
        Ok(Box::new(self.clone()))
    }
}
impl Handle for Camera {
    fn configuration(&self) -> Result<u8> {
        Ok(1)
    }
    fn kernel_driver_active(&self, _: u8) -> Result<bool> {
        panic!("the interface is not ours to touch")
    }
    fn detach_kernel_driver(&self, _: u8) -> Result<()> {
        panic!("that needs root")
    }
    fn claim(&self, _: u8) -> Result<()> {
        panic!("that needs root")
    }
    fn release(&self, _: u8) -> Result<()> {
        Ok(())
    }
    fn control_in(&self, kind: u8, _: u8, value: u16, _: u16, _: usize, _: u32) -> Result<Vec<u8>> {
        if kind == 0x80 {
            let text: Vec<u8> = "JT5295 SDK Mass Storage".encode_utf16().flat_map(u16::to_le_bytes).collect();
            return Ok(if value & 0xff == 0 { vec![4, 3, 9, 4] } else { [&[text.len() as u8 + 2, 3][..], &text].concat() });
        }
        let e = self.0.lock().unwrap();
        // by the sequence number: a program that left has not answered the request before
        let until = Instant::now() + Duration::from_secs(3);
        while let Ok(answer) = e.answers.recv_timeout(until.saturating_duration_since(Instant::now())) {
            if answer.get(5..16) == e.last.get(5..16) {
                return Ok(answer);
            }
        }
        Err(Error::usb("timeout"))
    }
    fn control_out(&self, _: u8, _: u8, _: u16, _: u16, data: &[u8], _: u32) -> Result<usize> {
        assert!(data.len() <= 512, "endpoint 0 takes no more");
        let mut e = self.0.lock().unwrap();
        e.last = data.to_vec();
        let hex: String = data.iter().map(|b| format!("{b:02x}")).collect();
        writeln!(e.requests, "{hex}").map_err(|why| Error::usb(why.to_string()))?;
        Ok(data.len())
    }
    fn bulk_in(&self, _: u8, _: usize, _: u32) -> Result<Vec<u8>> {
        panic!("no bulk endpoint here")
    }
    fn bulk_out(&self, _: u8, _: &[u8], _: u32) -> Result<usize> {
        panic!("no bulk endpoint here")
    }
}

/// The emulator with `first` running, and the computer it is plugged into.
fn plugged(name: &str, first: &str, more: &[String]) -> (Host, Camera, PathBuf) {
    let folder = std::env::temp_dir().join(format!("vpc-takeover-{}-{name}", std::process::id()));
    let camera = Camera::start(first, &folder, more);
    std::thread::sleep(Duration::from_millis(1500));
    let bus = camera.clone();
    let host = Host { run: folder.clone(), home: folder.clone(), bus: Box::new(move || Ok(Box::new(bus.clone()))), unmount: || () };
    (host, camera, folder)
}
/// The build that answers now, and what the emulator had to say.
fn end((host, camera, folder): (Host, Camera, PathBuf)) -> (String, String) {
    let build = vpc_usb::apxd::Client::connect(&host).and_then(|mut c| c.info()).map_or_else(|e| e.to_string(), |i| i["build_id"].as_str().unwrap().into());
    drop((host, camera));
    let log = std::fs::read_to_string(folder.join("log.txt")).unwrap();
    let _ = std::fs::remove_dir_all(folder);
    for stale in ["OLD CODE", "OLD DATA", "NOT WRITTEN BACK"] {
        assert!(!log.contains(stale), "{stale}: {log}");
    }
    (build, log)
}
fn build(program: &str) -> String {
    program::load(&Path::new(ROOT).join(program)).unwrap().build
}
fn works(name: &str, first: &str, second: &str) {
    let session = plugged(name, first, &[]);
    let outcome = launch::main(&session.0, &[Path::new(ROOT).join(second).display().to_string()]);
    let (now, log) = end(session);
    assert_eq!(outcome, Ok(0), "{log}");
    assert_eq!(now, build(second), "{log}");
    assert!(!log.contains("BootROM loader entered"), "{log}");
}

const HELLO: &str = "rust-sdk/example/build/hello.elf";
const DEMO: &str = "rust-sdk/demo/build/demo.elf";
const LAUNCHER: &str = "rust-sdk/launcher/build/launcher.elf";
const CAMERA: &str = "rust-sdk/camera-app/build/camera.elf";

#[test]
fn over_the_example() {
    works("example", HELLO, DEMO);
}
#[test]
fn over_the_camera_application() {
    works("camera", CAMERA, HELLO);
}
#[test]
fn the_camera_application_over_a_program() {
    works("application", DEMO, CAMERA);
}
#[test]
fn over_the_launcher() {
    works("launcher", LAUNCHER, HELLO);
}
#[test]
fn the_launcher_over_a_program() {
    works("menu", HELLO, LAUNCHER);
}
/// Two in a row: the first new program can be replaced as well.
#[test]
fn twice() {
    let session = plugged("twice", HELLO, &[]);
    for next in ["rust-sdk/keymeasure/build/keys.elf", HELLO] {
        assert_eq!(launch::main(&session.0, &[format!("{ROOT}/{next}")]), Ok(0));
    }
    let (now, log) = end(session);
    assert_eq!(now, build(HELLO), "{log}");
}
/// The camera application in the flash, with the starter that is in the cameras; the demo runs, sent over USB.
#[test]
fn through_a_restart() {
    let image = std::env::temp_dir().join(format!("vpc-takeover-{}.bin", std::process::id()));
    let file = image.display().to_string();
    let made = Command::new("python3")
        .current_dir(ROOT)
        .args(["tools/flash_image.py", "--starter", "rust-sdk/flashboot/installed/flashboot.elf", "build", CAMERA, &file])
        .stdout(Stdio::null())
        .status();
    assert!(made.unwrap().success());
    let session = plugged("restart", DEMO, &["--flash".into(), file, "--restart".into()]);
    let outcome = launch::main(&session.0, &["--restart".into(), Path::new(ROOT).join(HELLO).display().to_string()]);
    let (now, log) = end(session);
    std::fs::remove_file(image).unwrap();
    assert_eq!(outcome, Ok(0), "{log}");
    assert_eq!(now, build(HELLO), "{log}");
    assert!(log.contains("camera: ") && !log.contains("BootROM loader entered"), "{log}");
}
/// VPC_OVER=FIRST[:SECOND], paths from the repository's folder: one launch, for trying them all.
#[test]
#[ignore = "one launch, of the programs in VPC_OVER"]
fn over_any() {
    let both = std::env::var("VPC_OVER").unwrap();
    let (first, second) = both.split_once(':').unwrap_or((&both, HELLO));
    works(&first.replace('/', "_"), first, second);
}
