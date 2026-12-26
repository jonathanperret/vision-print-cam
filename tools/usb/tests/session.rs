//! Whole sessions of the tools with a made-up camera (fake/mod.rs): every USB call is written down and compared with what the Python tools
//! made of the same camera. Their calls are in golden/; `python` below, which needs the Python tools and pyusb, compares the two directly:
//!     cargo test --test session -- --ignored           with rust-sdk/demo/build/demo.elf, and each side with the other's broker
//!     VPC_GOLDEN=1 cargo test --test session -- --ignored           the same, and writes golden/ from the Python tools' calls
mod fake;
use fake::{Mode, Shared};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};
use vpc_usb::{Host, apxd, broker, dump, launch, scsi};

const HERE: &str = env!("CARGO_MANIFEST_DIR");

/// Name, the state the camera is in, the command.
type Case = (&'static str, Mode, &'static [&'static str]);
const CASES: &[Case] = &[
    ("launch-stock", Mode::Stock, &["launch", "PROGRAM", "--loader"]),
    ("launch-loader", Mode::Loader, &["launch", "PROGRAM", "--loader"]),
    ("launch-image", Mode::Image, &["launch", "PROGRAM", "--loader"]),
    ("launch-disk", Mode::Disk, &["launch", "PROGRAM", "--loader"]),
    ("launch-disk-scsi", Mode::Disk, &["launch", "PROGRAM", "--scsi"]),
    ("launch-other-board", Mode::OtherBoard, &["launch", "PROGRAM", "--loader"]),
    ("launch-dry", Mode::Stock, &["launch", "PROGRAM", "--dry-run"]),
    ("apxd-info", Mode::Image, &["apxd", "info"]),
    ("apxd-logs", Mode::Image, &["apxd", "logs"]),
    ("apxd-irq", Mode::Image, &["apxd", "irq"]),
    ("apxd-read", Mode::Image, &["apxd", "read", "2000100", "2010"]),
    ("apxd-reboot", Mode::Image, &["apxd", "reboot"]),
    ("apxd-disk-info", Mode::Disk, &["apxd", "info"]),
    ("apxd-disk-read", Mode::Disk, &["apxd", "read", "2000100", "20"]),
    ("apxd-none", Mode::Loader, &["apxd", "info"]),
];
const DUMP: Case = ("camdump", Mode::Stock, &["camdump"]);

/// One test at a time: a broker that starts narrows the umask of the whole process for a moment, and what another test makes just then is closed to it.
static ALONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Folder(PathBuf);
impl Folder {
    fn new() -> Folder {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!("vu{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&path).unwrap();
        Folder(path)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn wait_for(path: &Path) {
    let start = Instant::now();
    while !path.exists() {
        assert!(start.elapsed() < Duration::from_secs(20), "{} did not appear", path.display());
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(50)); // bound, then listening
}
fn host(camera: &Shared, folder: &Path) -> Host {
    let camera = camera.clone();
    Host { run: folder.into(), home: folder.into(), bus: Box::new(move || Ok(Box::new(camera.clone()))), unmount: || () }
}

/// A program of three pieces, the last one cleared, made as tools/program_file.py does.
fn program() -> Vec<u8> {
    let code: Vec<u8> = (0..5000u32).map(|n| (n * 7 ^ n >> 5) as u8).collect();
    let (one, two) = (&code[..3001], &code[3001..]);
    let words = |list: &[u32]| list.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>();
    let (note, start) = (52 + 32 * 3, 52 + 32 * 3 + 68);
    let place = |address: u32, from: u32| from + (address.wrapping_sub(from) & 511);
    let (first, second) = (0x0200_0000, 0x0201_0100);
    let at1 = place(first, start);
    let at2 = place(second, at1 + one.len() as u32);
    let mut file = [&b"\x7fELF\x01\x01\x01"[..], &[0; 9], &words(&[92 << 16 | 2, 1, first + 8, 52, 0, 0, 32 << 16 | 52, 3, 0])].concat();
    file.extend(words(&[4, note, 0, 0, 68, 68, 4, 4]));
    file.extend(words(&[1, at1, first, first, one.len() as u32, one.len() as u32, 5, 512]));
    file.extend(words(&[1, at2, second, second, two.len() as u32, two.len() as u32 + 777, 6, 512]));
    file.extend(words(&[6, 48, 1]));
    file.extend(b"VPCAM\0\0\0\x01\0\0\0vision-211646\0\0\0a test, not a program\0\0\0");
    let crc = [&file[..], one, two].concat().iter().fold(!0u32, |crc, &b| {
        (0..8).fold(crc ^ b as u32, |c, _| if c & 1 != 0 { 0xedb8_8320 ^ c >> 1 } else { c >> 1 })
    });
    file.extend(words(&[!crc]));
    assert_eq!(file.len(), start as usize);
    file.resize(at1 as usize, 0);
    file.extend(one);
    file.resize(at2 as usize, 0);
    file.extend(two);
    file
}

struct Done {
    log: Vec<String>,
    code: i32,
    started: Option<u32>,
    dump: Vec<(String, Vec<u8>)>,
}
fn results(camera: &Shared, folder: &Path, code: i32) -> Done {
    let camera = camera.0.lock().unwrap();
    let mut dump = Vec::new();
    for folder in std::fs::read_dir(folder.join("Backups/print-camera-211646")).into_iter().flatten() {
        for file in std::fs::read_dir(folder.unwrap().path()).unwrap() {
            let path = file.unwrap().path();
            dump.push((path.file_name().unwrap().to_string_lossy().into(), std::fs::read(&path).unwrap()));
        }
    }
    dump.sort();
    Done { log: camera.log.clone(), code, started: camera.started, dump }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Side {
    Rust,
    Python,
}
fn python(camera: &Shared, folder: &Path, tool: &str, args: &[String]) -> Child {
    let main = PathBuf::from(std::env::var("VPC_MAIN").unwrap_or(format!("{HERE}/../../../vision-print-cam")));
    let link = folder.join("cam");
    if !link.exists() {
        camera.serve(&link);
    }
    let mut command = Command::new(main.join(".venv/bin/python"));
    command.arg(format!("{HERE}/tests/python/shim.py")).arg(link).arg(folder).arg(main.join("apxtool/src")).arg(tool).args(args);
    command.env("HOME", folder).env("PYTHONDONTWRITEBYTECODE", "1").env_remove("CLAUDECODE").stdout(Stdio::null()).spawn().unwrap()
}

/// One session, with the client of one side and the broker of one side.
fn session(case: Case, file: &Path, client: Side, server: Side) -> Done {
    let (_, mode, words) = case;
    let (folder, camera) = (Folder::new(), Shared::new(mode));
    let folder = &folder.0;
    let args: Vec<String> = words[1..].iter().map(|w| if *w == "PROGRAM" { file.display().to_string() } else { w.to_string() }).collect();
    let needs_broker = words[0] != "apxd" && !words.contains(&"--dry-run");
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let mut other = None;
        if needs_broker {
            match server {
                Side::Rust => {
                    let (camera, stop) = (camera.clone(), &stop);
                    scope.spawn(move || {
                        let mut backend = scsi::Direct::new(Box::new(camera));
                        broker::serve(&mut backend, &folder.join("camusb.sock"), &|| stop.load(Ordering::Relaxed)).unwrap();
                    });
                }
                Side::Python => other = Some(python(&camera, folder, "camusb", &[])),
            }
            wait_for(&folder.join("camusb.sock"));
        }
        let code = match client {
            Side::Rust => {
                let host = host(&camera, folder);
                let outcome = match words[0] {
                    "launch" => launch::main(&host, &args),
                    "apxd" => apxd::main(&host, &args),
                    _ => dump::main(&host, &args),
                };
                outcome.unwrap_or_else(|why| {
                    println!("{why}");
                    1
                })
            }
            Side::Python => {
                let tool = match words[0] {
                    "launch" => "ramlaunch",
                    other => other,
                };
                // the Python tool knows no other way
                let args: Vec<String> = args.iter().filter(|a| *a != "--loader").cloned().collect();
                python(&camera, folder, tool, &args).wait().unwrap().code().unwrap()
            }
        };
        stop.store(true, Ordering::Relaxed);
        if let Some(mut broker) = other {
            broker.kill().unwrap(); // our own child
            broker.wait().unwrap();
        }
        results(&camera, folder, code)
    })
}

/// The record as kept in golden/: of a long one, the beginning and the checksum of it all.
fn short(done: &Done) -> String {
    let all = done.log.join("\n") + "\n";
    let head = if done.log.len() > 400 { done.log[..200].join("\n") + "\n" } else { all.clone() };
    format!("{head}exit {}, {} calls, sha256 {}\n", done.code, done.log.len(), vpc_usb::cam::sha256(all.as_bytes()))
}
fn golden(name: &str) -> PathBuf {
    PathBuf::from(format!("{HERE}/tests/golden/{name}.txt"))
}
fn same(name: &str, one: &str, other: &str) {
    if let Some((n, (a, b))) = one.lines().zip(other.lines()).enumerate().find(|(_, (a, b))| a != b) {
        panic!("{name}, line {}:\n  {a}\n  {b}", n + 1);
    }
    assert_eq!(one.lines().count(), other.lines().count(), "{name}");
}
fn check(case: Case, done: &Done) {
    let launched = case.2[0] == "launch" && !["launch-dry", "launch-other-board"].contains(&case.0);
    assert_eq!(done.started.is_some(), launched, "{}", case.0);
    if case.0 == "camdump" {
        let names: Vec<&str> = done.dump.iter().map(|f| f.0.as_str()).collect();
        assert_eq!(names, ["bootrom.bin", "flash-1.bin", "flash-2.bin"]);
        assert!(done.dump[0].1 == vpc_usb::cam::ROM && done.dump[1].1 == fake::Camera::new(Mode::Stock).flash && done.dump[1].1 == done.dump[2].1);
    }
}

#[test]
fn the_calls_are_those_of_the_python_tools() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let folder = Folder::new();
    let file = folder.0.join("test.elf");
    std::fs::write(&file, program()).unwrap();
    for case in CASES.iter().chain([&DUMP]) {
        let done = session(*case, &file, Side::Rust, Side::Rust);
        check(*case, &done);
        same(case.0, &std::fs::read_to_string(golden(case.0)).unwrap(), &short(&done));
    }
}

/// Without --loader, where no program can take the receiver (tests/receiver.rs has where one can).
#[test]
fn the_loader_is_the_way_when_there_is_no_other() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let folder = Folder::new();
    let file = folder.0.join("test.elf");
    std::fs::write(&file, program()).unwrap();
    // Image and Disk are programs without the request to call a routine
    for mode in [Mode::Stock, Mode::Loader, Mode::Image, Mode::Disk, Mode::OtherBoard] {
        let done = session(("launch", mode, &["launch", "PROGRAM"]), &file, Side::Rust, Side::Rust);
        let refused = mode == Mode::OtherBoard;
        assert_eq!((done.started.is_some(), done.code), (!refused, refused as i32), "{mode:?}");
    }
}

#[test]
#[ignore = "needs the Python tools, pyusb and apxtool"]
fn python_side_by_side() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let folder = Folder::new();
    let made = folder.0.join("test.elf");
    std::fs::write(&made, program()).unwrap();
    let demo = PathBuf::from(format!("{HERE}/../../rust-sdk/demo/build/demo.elf"));
    let write = std::env::var_os("VPC_GOLDEN").is_some();
    for case in CASES.iter().chain([&DUMP]) {
        let is_launch = case.2[0] == "launch";
        for file in [&made, &demo].into_iter().take(1 + is_launch as usize) {
            let reference = session(*case, file, Side::Python, Side::Python);
            check(*case, &reference);
            if write && *file == made {
                std::fs::write(golden(case.0), short(&reference)).unwrap();
            }
            let mixed = [(Side::Rust, Side::Rust), (Side::Rust, Side::Python), (Side::Python, Side::Rust)];
            for (client, server) in mixed.into_iter().take(if case.2[0] == "apxd" { 1 } else { 3 }) {
                let done = session(*case, file, client, server);
                check(*case, &done);
                same(&format!("{} {client:?} client, {server:?} broker", case.0), &reference.log.join("\n"), &done.log.join("\n"));
                assert_eq!(done.code, reference.code, "{}", case.0);
            }
            eprintln!("{} {}: {} calls, the same", case.0, file.file_name().unwrap().display(), reference.log.len());
        }
    }
}

#[test]
fn the_broker_refuses_nonsense_and_goes_on() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new();
    let path = folder.0.join("camusb.sock");
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let mut backend = scsi::Direct::new(Box::new(Shared::new(Mode::Loader)));
            broker::serve(&mut backend, &path, &|| stop.load(Ordering::Relaxed)).unwrap();
        });
        wait_for(&path);
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        let stream = std::os::unix::net::UnixStream::connect(&path).unwrap();
        let mut replies = BufReader::new(stream.try_clone().unwrap()).lines();
        let mut ask = |line: &str| {
            (&stream).write_all(format!("{line}\n").as_bytes()).unwrap();
            replies.next().unwrap().unwrap()
        };
        for bad in [
            "no", "{}", r#"{"op":"format"}"#, r#"{"op":"cmd","args":{}}"#, r#"{"op":"seen","args":{"x":1}}"#, r#"{"op":"claim"}"#,
            r#"{"op":"select","args":{"kind":"mouse"}}"#, r#"{"op":"cmd","args":{"cdb":"12"}}"#,
        ] {
            assert!(ask(bad).starts_with(r#"{"error":"Error","message":"#), "{bad}");
        }
        assert_eq!(ask(r#"{"op": "seen"}"#), r#"{"result":["1908:3319"]}"#);
        assert_eq!(ask(r#"{"op": "select", "args": {"kind": "stock"}}"#), r#"{"result":false}"#);
        assert_eq!(ask(r#"{"op": "select", "args": {"kind": "loader"}}"#), r#"{"result":true}"#);
        assert_eq!(ask(r#"{"op": "claim", "args": {}}"#), r#"{"result":true}"#);
        for bad in [r#"{"cdb":"","length":0}"#, r#"{"cdb":"12","length":65537}"#, r#"{"cdb":"12","timeout":0}"#, r#"{"cdb":"1é"}"#, r#"{"cdb":"12","length":-1}"#] {
            assert!(ask(&format!(r#"{{"op":"cmd","args":{bad}}}"#)).contains("error"), "{bad}");
        }
        assert_eq!(ask(r#"{"op": "release", "args": {}}"#), r#"{"result":true}"#);
        // a second broker leaves the first one its socket
        let mut second = scsi::Direct::new(Box::new(Shared::new(Mode::Loader)));
        drop(stream);
        drop(replies);
        assert!(broker::serve(&mut second, &path, &|| true).unwrap_err().contains("already running"));
        stop.store(true, Ordering::Relaxed);
    });
    assert!(!path.exists());
}
