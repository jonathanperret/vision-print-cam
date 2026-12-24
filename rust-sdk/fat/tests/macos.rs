//! With macOS's own tools: volumes it makes, uses and checks. Only on image files, attached by `hdiutil`; a device is used only after looking up
//! that it is the image's.
#![cfg(target_os = "macos")]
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

struct Attached(String);
impl Attached {
    fn new(image: &Path, mount: Option<&Path>) -> Attached {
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

/// fsck of the volume, in its partition if `part`.
fn fsck(folder: &Folder, i: &Image, kind: Kind, part: bool) {
    let path = folder.0.join("checked.img");
    i.save(&path);
    let a = Attached::new(&path, None);
    let node = if part { format!("{}s{}", a.raw(), if i.get(0)[450] != 0 { 1 } else { 2 }) } else { a.raw() };
    let (ok, out) = run(if kind == Kind::ExFat { "/sbin/fsck_exfat" } else { "/sbin/fsck_msdos" }, &["-n", &node]);
    println!("{out}");
    let complaint = ["FIXED", "FIX", "Lost", "lost", "incorrect", "Invalid", "invalid", "corrupt", "truncat", "mismatch", "wrong"].iter().any(|w| out.contains(w));
    assert!(ok && !complaint, "{kind:?}: {out}");
}

const NEW: [(Kind, u32, &[&str]); 5] = [
    (Kind::Fat12, 8 << 11, &["/sbin/newfs_msdos", "-F", "12", "-v", "TEST"]),
    (Kind::Fat16, 64 << 11, &["/sbin/newfs_msdos", "-F", "16", "-v", "TEST"]),
    (Kind::Fat32, 64 << 11, &["/sbin/newfs_msdos", "-F", "32", "-c", "1", "-v", "TEST"]),
    (Kind::ExFat, 32 << 11, &["/sbin/newfs_exfat", "-v", "TEST"]),
    (Kind::ExFat, 200 << 11, &["/sbin/newfs_exfat", "-b", "131072"]),
];

#[test]
fn volumes_made_by_macos() {
    for (n, (kind, sectors, tool)) in NEW.into_iter().enumerate() {
        let folder = Folder::new(&format!("made{n}"));
        let path = folder.0.join("new.img");
        Ram::new(sectors).0.borrow().save(&path);
        {
            let a = Attached::new(&path, None);
            let (ok, out) = run(tool[0], &[&tool[1..], &[&a.raw()]].concat());
            assert!(ok, "{out}");
        }
        // used at random, then checked
        let ram = Ram::of(Image::load(&path));
        play(&ram, kind, 50 + n as u64, 700);
        fsck(&folder, &ram.0.borrow(), kind, false);

        // used by macOS, read by us; then more by us, read by macOS
        ram.0.borrow().save(&path);
        let mount = folder.0.join("mounted");
        std::fs::create_dir_all(&mount).unwrap();
        let old = check(&ram.0.borrow(), false).unwrap();
        {
            let _a = Attached::new(&path, Some(&mount));
            for (name, bytes) in &old {
                match bytes {
                    Some(b) => assert!(std::fs::read(format!("{}{name}", mount.display())).unwrap() == *b, "{name}"),
                    None => assert!(std::fs::metadata(format!("{}{name}", mount.display())).unwrap().is_dir()),
                }
            }
            std::fs::create_dir(mount.join("From macOS")).unwrap();
            for k in 0..60 {
                std::fs::write(mount.join(format!("From macOS/file {k} éà.txt")), vec![k as u8; k * 333]).unwrap();
                std::fs::write(mount.join(format!("From macOS/S{k}.TXT")), b"short").unwrap();
            }
        }
        let ram = Ram::of(Image::load(&path));
        let mut v = volume(&ram);
        v.mount().unwrap();
        let mut e = Entry::EMPTY;
        for k in 0..60 {
            // macOS takes accents apart on some volumes
            let f = v.open(&format!("/from macos/FILE {k} ÉÀ.txt"), Mode::Read).or_else(|_| v.open(&format!("/from macos/FILE {k} E\u{301}A\u{300}.txt"), Mode::Read)).unwrap();
            let mut b = vec![0; 30000];
            let n = v.read(f, &mut b).unwrap();
            assert!(b[..n] == vec![k as u8; k * 333]);
            v.close(f).unwrap();
            v.stat(&format!("/From macOS/s{k}.txt"), &mut e).unwrap();
            if k % 2 == 0 {
                v.remove(&format!("/From macOS/s{k}.txt")).unwrap();
            }
        }
        let f = v.open("/From macOS/ours.txt", Mode::CreateNew).unwrap();
        v.write(f, &[b'o'; 123456]).unwrap();
        v.unmount().unwrap();
        fsck(&folder, &ram.0.borrow(), kind, false);
        ram.0.borrow().save(&path);
        let _a = Attached::new(&path, Some(&mount));
        assert!(std::fs::read(mount.join("From macOS/ours.txt")).unwrap() == [b'o'; 123456]);
        let time = std::fs::metadata(mount.join("From macOS/ours.txt")).unwrap().modified().unwrap();
        let (_, shown) = run("/usr/bin/stat", &["-f", "%Sm", "-t", "%Y-%m-%d %H:%M:%S", mount.join("From macOS/ours.txt").to_str().unwrap()]);
        assert_eq!(shown.trim(), "2026-12-24 13:14:16", "{time:?}");
    }
}

#[test]
fn volumes_made_here() {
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
        let _a = Attached::new(&path, Some(&mount));
        for (name, bytes) in check(&ram.0.borrow(), false).unwrap() {
            assert!(std::fs::read(format!("{}{name}", mount.display())).ok() == bytes, "{name}");
        }
    }
}
