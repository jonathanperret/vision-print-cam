//! With the computer's own tools and drivers, macOS's or Linux's: volumes it makes, uses and checks. Only on image files. Linux needs dosfstools,
//! exfatprogs and `sudo` without a password; where they are missing the tests pass without testing, but on GitHub.
#![cfg(any(target_os = "macos", target_os = "linux"))]
mod common;
use common::{play::play, *};
use fat::{Entry, Mode};
use std::path::{Path, PathBuf};
use std::process::Command;

fn run(program: &str, args: &[&str]) -> (bool, String) {
    let o = Command::new(program).args(args).output().unwrap();
    (o.status.success(), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}
struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Folder {
        let p = std::env::temp_dir().canonicalize().unwrap().join(format!("fat-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        Folder(p)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Where the partition of a card is: its number, first sector and sectors.
fn partition(i: &Image) -> (u32, u32, u32) {
    let s = i.get(0);
    let n = if s[450] != 0 { 0 } else { 1 };
    let word = |at: usize| u32::from_le_bytes([s[at], s[at + 1], s[at + 2], s[at + 3]]);
    (n as u32 + 1, word(446 + 16 * n + 8), word(446 + 16 * n + 12))
}

/// fsck of the volume, in its partition if `part`.
fn fsck(folder: &Folder, i: &Image, kind: Kind, part: bool) {
    let path = folder.0.join("checked.img");
    i.save(&path);
    let (ok, out) = system::fsck(&path, kind, part.then(|| partition(i)));
    println!("{out}");
    let complaint = ["FIXED", "FIX", "Lost", "lost", "incorrect", "Invalid", "invalid", "corrupt", "truncat", "mismatch", "wrong"].iter().any(|w| out.contains(w));
    assert!(ok && !complaint, "{kind:?}: {out}");
}

#[cfg(target_os = "macos")]
mod system {
    //! A device is used only after looking up that it is the image's.
    use super::*;

    pub struct Attached(String);
    impl Attached {
        pub fn new(image: &Path, mount: Option<&Path>) -> Attached {
            let mut args = vec!["attach", "-imagekey", "diskimage-class=CRawDiskImage", "-nobrowse"];
            match mount {
                Some(p) => args.extend(["-mountpoint", p.to_str().unwrap()]),
                None => args.push("-nomount"),
            }
            args.push(image.to_str().unwrap());
            let (ok, out) = run("hdiutil", &args);
            assert!(ok, "{out}");
            let node = out.split_whitespace().next().unwrap().to_string();
            assert!(node.strip_prefix("/dev/disk").is_some_and(|n| n.parse::<u32>().is_ok()), "{out}");
            // ours, says the list of attached images, which may be a little late
            let mut list = String::new();
            for _ in 0..20 {
                list = run("hdiutil", &["info"]).1;
                let mine = list.split("================").find(|part| part.lines().any(|l| l.split_whitespace().next() == Some(&node)));
                if mine.is_some_and(|m| m.contains(image.to_str().unwrap())) {
                    return Attached(node);
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            panic!("{node} is not {image:?}:\n{list}");
        }
        fn raw(&self) -> String {
            self.0.replace("/dev/disk", "/dev/rdisk")
        }
    }
    impl Drop for Attached {
        fn drop(&mut self) {
            for _ in 0..10 {
                if run("hdiutil", &["detach", &self.0]).0 {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
            println!("{} is still attached", self.0);
        }
    }
    pub fn ready() -> bool {
        true
    }
    pub fn mount(image: &Path, at: &Path, _: Kind, _: Option<(u32, u32, u32)>) -> Attached {
        Attached::new(image, Some(at))
    }
    pub fn fsck(image: &Path, kind: Kind, part: Option<(u32, u32, u32)>) -> (bool, String) {
        let a = Attached::new(image, None);
        let node = part.map_or(a.raw(), |(n, ..)| format!("{}s{n}", a.raw()));
        run(if kind == Kind::ExFat { "/sbin/fsck_exfat" } else { "/sbin/fsck_msdos" }, &["-n", &node])
    }
    pub fn make(image: &Path, tool: &[&str]) {
        let a = Attached::new(image, None);
        let (ok, out) = run(tool[0], &[&tool[1..], &[&a.raw()]].concat());
        assert!(ok, "{out}");
    }
    pub fn modified(file: &Path) -> String {
        run("/usr/bin/stat", &["-f", "%Sm", "-t", "%Y-%m-%d %H:%M:%S", file.to_str().unwrap()]).1
    }

    pub const NEW: [(Kind, u32, &[&str]); 5] = [
        (Kind::Fat12, 8 << 11, &["/sbin/newfs_msdos", "-F", "12", "-v", "TEST"]),
        (Kind::Fat16, 64 << 11, &["/sbin/newfs_msdos", "-F", "16", "-v", "TEST"]),
        (Kind::Fat32, 64 << 11, &["/sbin/newfs_msdos", "-F", "32", "-c", "1", "-v", "TEST"]),
        (Kind::ExFat, 32 << 11, &["/sbin/newfs_exfat", "-v", "TEST"]),
        (Kind::ExFat, 200 << 11, &["/sbin/newfs_exfat", "-b", "131072"]),
    ];
}

#[cfg(target_os = "linux")]
mod system {
    use super::*;

    fn root(args: &[&str]) -> (bool, String) {
        run("sudo", &[&["-n"], args].concat())
    }
    pub fn ready() -> bool {
        let found = |tool: &str| Command::new(tool).arg("--help").output().is_ok();
        let missing = if !["/sbin/mkfs.fat", "/sbin/fsck.fat", "/sbin/mkfs.exfat", "/sbin/fsck.exfat"].into_iter().all(found) {
            "dosfstools or exfatprogs"
        } else if !found("sudo") || !root(&["true"]).0 {
            "sudo without a password"
        } else {
            return true;
        };
        assert!(std::env::var_os("CI").is_none(), "missing: {missing}");
        println!("NOT TESTED, missing: {missing}");
        false
    }

    /// The image, or its partition, as a loop device.
    struct Device(String);
    impl Device {
        fn new(image: &Path, part: Option<(u32, u32, u32)>) -> Device {
            let (_, start, sectors) = part.unwrap_or((0, 0, 0));
            let (start, size) = (format!("--offset={}", start as u64 * 512), format!("--sizelimit={}", sectors as u64 * 512));
            // (a size of 0: to the end)
            let (ok, out) = root(&["losetup", &start, &size, "--show", "-f", image.to_str().unwrap()]);
            assert!(ok, "{out}");
            Device(out.trim().to_string())
        }
    }
    impl Drop for Device {
        fn drop(&mut self) {
            let (ok, out) = root(&["losetup", "-d", &self.0]);
            if !ok {
                println!("{} is still attached: {out}", self.0);
            }
        }
    }
    pub struct Mounted(PathBuf, #[allow(dead_code)] Device);
    impl Drop for Mounted {
        fn drop(&mut self) {
            let (ok, out) = root(&["umount", self.0.to_str().unwrap()]);
            if !ok {
                println!("{:?} is still mounted: {out}", self.0);
            }
        }
    }
    pub fn mount(image: &Path, at: &Path, kind: Kind, part: Option<(u32, u32, u32)>) -> Mounted {
        let device = Device::new(image, part);
        let owner = std::fs::metadata(at).unwrap();
        let owner = { use std::os::unix::fs::MetadataExt; format!("uid={},gid={}", owner.uid(), owner.gid()) };
        // The times on a card are local ones: taken for UTC here, and shown so by `modified`.
        let (name, options) = if kind == Kind::ExFat { ("exfat", format!("{owner},iocharset=utf8,time_offset=0")) } else { ("vfat", format!("{owner},utf8=1,tz=UTC")) };
        let (ok, out) = root(&["mount", "-t", name, "-o", &options, &device.0, at.to_str().unwrap()]);
        assert!(ok, "{out}");
        Mounted(at.to_path_buf(), device)
    }
    pub fn fsck(image: &Path, kind: Kind, part: Option<(u32, u32, u32)>) -> (bool, String) {
        let device = Device::new(image, part);
        root(&[if kind == Kind::ExFat { "/sbin/fsck.exfat" } else { "/sbin/fsck.fat" }, "-n", &device.0])
    }
    pub fn make(image: &Path, tool: &[&str]) {
        let device = Device::new(image, None);
        let (ok, out) = root(&[tool, &[&device.0]].concat());
        assert!(ok, "{out}");
    }
    pub fn modified(file: &Path) -> String {
        run("env", &["TZ=UTC", "stat", "-c", "%y", file.to_str().unwrap()]).1.chars().take(19).collect()
    }

    pub const NEW: [(Kind, u32, &[&str]); 5] = [
        (Kind::Fat12, 8 << 11, &["/sbin/mkfs.fat", "-F", "12", "-n", "TEST"]),
        (Kind::Fat16, 64 << 11, &["/sbin/mkfs.fat", "-F", "16", "-n", "TEST"]),
        (Kind::Fat32, 64 << 11, &["/sbin/mkfs.fat", "-F", "32", "-s", "1", "-n", "TEST"]),
        (Kind::ExFat, 32 << 11, &["/sbin/mkfs.exfat", "-L", "TEST"]),
        (Kind::ExFat, 200 << 11, &["/sbin/mkfs.exfat", "-c", "128K"]),
    ];
}

#[test]
fn volumes_made_by_the_system() {
    if !system::ready() {
        return;
    }
    for (n, (kind, sectors, tool)) in system::NEW.into_iter().enumerate() {
        let folder = Folder::new(&format!("made{n}"));
        let path = folder.0.join("new.img");
        Ram::new(sectors).0.borrow().save(&path);
        system::make(&path, tool);
        // used at random, then checked
        let ram = Ram::of(Image::load(&path));
        play(&ram, kind, 50 + n as u64, 700);
        fsck(&folder, &ram.0.borrow(), kind, false);

        // used by the system, read by us; then more by us, read by the system
        ram.0.borrow().save(&path);
        let mount = folder.0.join("mounted");
        std::fs::create_dir_all(&mount).unwrap();
        let old = check(&ram.0.borrow(), false).unwrap();
        {
            let _a = system::mount(&path, &mount, kind, None);
            for (name, bytes) in &old {
                match bytes {
                    Some(b) => assert!(std::fs::read(format!("{}{name}", mount.display())).unwrap() == *b, "{name}"),
                    None => assert!(std::fs::metadata(format!("{}{name}", mount.display())).unwrap().is_dir()),
                }
            }
            std::fs::create_dir(mount.join("From outside")).unwrap();
            for k in 0..60 {
                std::fs::write(mount.join(format!("From outside/file {k} éà.txt")), vec![k as u8; k * 333]).unwrap();
                std::fs::write(mount.join(format!("From outside/S{k}.TXT")), b"short").unwrap();
            }
        }
        let ram = Ram::of(Image::load(&path));
        let mut v = volume(&ram);
        v.mount().unwrap();
        let mut e = Entry::EMPTY;
        for k in 0..60 {
            // macOS takes accents apart on some volumes
            let f = v.open(&format!("/from OUTSIDE/FILE {k} ÉÀ.txt"), Mode::Read).or_else(|_| v.open(&format!("/from OUTSIDE/FILE {k} E\u{301}A\u{300}.txt"), Mode::Read)).unwrap();
            let mut b = vec![0; 30000];
            let n = v.read(f, &mut b).unwrap();
            assert!(b[..n] == vec![k as u8; k * 333]);
            v.close(f).unwrap();
            v.stat(&format!("/From outside/s{k}.txt"), &mut e).unwrap();
            if k % 2 == 0 {
                v.remove(&format!("/From outside/s{k}.txt")).unwrap();
            }
        }
        let f = v.open("/From outside/ours.txt", Mode::CreateNew).unwrap();
        v.write(f, &[b'o'; 123456]).unwrap();
        v.unmount().unwrap();
        fsck(&folder, &ram.0.borrow(), kind, false);
        ram.0.borrow().save(&path);
        let _a = system::mount(&path, &mount, kind, None);
        assert!(std::fs::read(mount.join("From outside/ours.txt")).unwrap() == [b'o'; 123456]);
        let shown = system::modified(&mount.join("From outside/ours.txt"));
        assert_eq!(shown.trim(), "2026-12-24 13:14:16");
    }
}

#[test]
fn volumes_made_here() {
    if !system::ready() {
        return;
    }
    for (n, (kind, spc, clusters)) in [(Kind::Fat12, 2, 3000), (Kind::Fat16, 1, 9000), (Kind::Fat32, 1, 70000), (Kind::ExFat, 8, 3000)].into_iter().enumerate() {
        let folder = Folder::new(&format!("here{n}"));
        let ram = Ram::of(make(kind, spc, clusters, 0));
        fsck(&folder, &ram.0.borrow(), kind, false);
        for seed in 1..=3 {
            let ram = Ram::of(make(kind, spc, clusters, 0));
            play(&ram, kind, 70 + seed, 900);
            fsck(&folder, &ram.0.borrow(), kind, false);
        }
    }
}

#[test]
fn formatted_here() {
    if !system::ready() {
        return;
    }
    for (n, megabytes) in [4, 60, 122, 1900, 3724, 15193].into_iter().enumerate() {
        let folder = Folder::new(&format!("formatted{n}"));
        let ram = Ram::new(megabytes * 2048);
        let mut v = volume(&ram);
        v.format().unwrap();
        let kind = [Kind::Fat12, Kind::Fat16, Kind::Fat32][if megabytes <= 64 { 0 } else if megabytes <= 2048 { 1 } else { 2 }];
        fsck(&folder, &ram.0.borrow(), kind, true);
        play(&ram, kind, 90 + n as u64, 300);
        fsck(&folder, &ram.0.borrow(), kind, true);
        let (path, mount) = (folder.0.join("card.img"), folder.0.join("mounted"));
        std::fs::create_dir_all(&mount).unwrap();
        ram.0.borrow().save(&path);
        let _a = system::mount(&path, &mount, kind, Some(partition(&ram.0.borrow())));
        for (name, bytes) in check(&ram.0.borrow(), false).unwrap() {
            assert!(std::fs::read(format!("{}{name}", mount.display())).ok() == bytes, "{name}");
        }
    }
}
