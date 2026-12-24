//! On volumes made in memory: a long random use against a model, the power going at any write, damaged volumes, speed in numbers of transfers.
mod common;
use common::{play::play, *};
use fat::{Entry, Error, Format, Mode};
use std::time::{Duration, Instant};

fn random(kind: Kind, sizes: &[(usize, usize, usize)]) {
    let steps = std::env::var("FAT_STEPS").ok().and_then(|s| s.parse().ok()).unwrap_or(1500);
    for (n, &(spc, clusters, start)) in sizes.iter().enumerate() {
        for seed in 1..=4 {
            play(&Ram::of(make(kind, spc, clusters, start)), kind, seed + 10 * n as u64, steps);
        }
    }
}
#[test]
fn random_fat12() {
    random(Kind::Fat12, &[(1, 4000, 0), (8, 300, 63), (4, 1500, 1)]);
}
#[test]
fn random_fat16() {
    random(Kind::Fat16, &[(1, 5000, 0), (2, 9000, 63), (8, 4200, 129)]);
}
#[test]
fn random_fat32() {
    random(Kind::Fat32, &[(1, 3000, 0), (1, 70000, 63), (8, 1200, 2048)]);
}
#[test]
fn random_exfat() {
    random(Kind::ExFat, &[(1, 3000, 0), (8, 1000, 63), (64, 400, 2048), (1, 9000, 1)]);
}

/// The power goes at any write: the volume can still be used, and what was synced before is there.
#[test]
fn power_cut() {
    for kind in KINDS {
        let clusters = if kind == Kind::Fat16 { 4200 } else { 600 };
        let ram = Ram::of(make(kind, 2, clusters, 7));
        let mut v = volume(&ram);
        v.mount().unwrap();
        v.create_dir("/KEPT").unwrap();
        let old: Vec<u8> = (0..30000u32).map(|i| (i * 7) as u8).collect();
        for n in 0..12 {
            let f = v.open(&format!("/KEPT/a name of file {n}"), Mode::CreateNew).unwrap();
            v.write(f, &old[n * 100..]).unwrap();
            v.close(f).unwrap();
        }
        v.unmount().unwrap();
        let before = ram.0.borrow().copy();
        for cut in 0.. {
            let ram = Ram::of(before.copy());
            ram.0.borrow_mut().power = Some(cut);
            let mut v = volume(&ram);
            v.mount().unwrap();
            let done = (|| {
                let a = v.open("/new file with a long name.bin", Mode::Replace)?;
                let b = v.open("/KEPT/a name of file 3", Mode::Append)?;
                for i in 0..20 {
                    v.write(a, &old[..3000 + i])?;
                    v.write(b, &old[..100])?;
                }
                v.sync(b)?;
                v.close(a)?;
                v.remove("/KEPT/a name of file 5")?;
                v.rename("/KEPT/a name of file 6", "/moved")?;
                v.create_dir("/another")?;
                v.unmount()
            })();
            assert_eq!(done.is_err(), ram.0.borrow().gone);
            let left = ram.0.borrow().copy();
            if done.is_ok() {
                check(&left, false).unwrap();
                break;
            }
            // our own reading: the other reader is stricter about halves of things that do no harm
            let ram = Ram::of(left);
            let mut v = volume(&ram);
            v.mount().unwrap();
            for n in (0..12).filter(|n| ![3, 5, 6].contains(n)) {
                let f = v.open(&format!("/KEPT/a name of file {n}"), Mode::Read).unwrap();
                let mut got = vec![0; 40000];
                let len = v.read(f, &mut got).unwrap();
                assert!(got[..len] == old[n * 100..], "{kind:?} {cut}: {n}");
                v.close(f).unwrap();
            }
            let f = v.open("/KEPT/a name of file 3", Mode::Read).unwrap();
            let mut got = vec![0; 40000];
            let len = v.read(f, &mut got).unwrap();
            assert!(got[..len][..29700] == old[300..], "{kind:?} {cut}: 3");
            // and it was never anywhere else than at one of its two names
            assert!(["/KEPT/a name of file 6", "/moved"].iter().any(|p| v.stat(p, &mut Entry::EMPTY.clone()).is_ok()), "{kind:?} {cut}");
        }
    }
}

/// Everything done to a volume with bytes changed at random: errors, no panic, no end not reached, nothing outside (the disk panics).
#[test]
fn damaged() {
    let rounds = std::env::var("FAT_ROUNDS").ok().and_then(|s| s.parse().ok()).unwrap_or(400);
    let mut longest = Duration::ZERO;
    for kind in KINDS {
        let clusters = if kind == Kind::Fat16 { 4200 } else { 1000 };
        let ram = Ram::of(make(kind, 1, clusters, 1));
        let mut v = volume(&ram);
        v.mount().unwrap();
        for d in ["/D", "/D/E", "/été long name"] {
            v.create_dir(d).unwrap();
            for n in 0..8 {
                let f = v.open(&format!("{d}/file number {n}"), Mode::Replace).unwrap();
                v.write(f, &vec![n as u8; n * 1500]).unwrap();
                v.close(f).unwrap();
            }
        }
        v.unmount().unwrap();
        let sound = ram.0.borrow().copy();
        // the sectors that say something
        let meta: Vec<u32> = (0..sound.sectors).filter(|&s| sound.get(s).iter().any(|&b| b > 7)).collect();
        let mut r = Rng(99);
        for _ in 0..rounds {
            let mut i = sound.copy();
            for _ in 0..1 + r.below(30) {
                let s = meta[r.below(meta.len())];
                let mut b = i.get(s);
                b[r.below(512)] = if r.below(3) == 0 { 0xff } else { r.next() as u8 };
                i.set(s, &b);
            }
            let start = Instant::now();
            let ram = Ram::of(i);
            let mut v = volume(&ram);
            if v.mount().is_err() {
                continue;
            }
            let mut e = Entry::EMPTY;
            let mut buffer = vec![0; 5000];
            let mut paths = vec![];
            for d in ["/", "/D", "/D/E", "/été long name"] {
                if let Ok(mut l) = v.list(d) {
                    let mut n = 0;
                    while let Ok(true) = v.next(&mut l, &mut e) {
                        n += 1;
                        if n < 40 {
                            paths.push(format!("{d}/{}", e.name().collect::<String>()));
                        }
                    }
                }
            }
            let _ = v.free_bytes();
            for (n, p) in paths.iter().enumerate() {
                let mode = [Mode::Read, Mode::Edit, Mode::Append, Mode::Replace][n % 4];
                if let Ok(f) = v.open(p, mode) {
                    let _ = v.read(f, &mut buffer);
                    let _ = v.seek(f, v.len(f) / 2 + 700);
                    let _ = v.write(f, &buffer);
                    if n % 3 == 0 {
                        let _ = v.seek(f, 100);
                        let _ = v.truncate(f);
                    }
                    let _ = v.close(f);
                }
                match n % 5 {
                    0 => drop(v.remove(p)),
                    1 => drop(v.rename(p, &format!("/D/renamed {n}"))),
                    _ => {}
                }
            }
            let _ = v.create_dir("/D/new");
            let _ = v.unmount();
            longest = longest.max(start.elapsed());
        }
    }
    println!("longest: {longest:?}");
    assert!(longest < Duration::from_secs(5));
}

#[test]
fn taken_out() {
    for kind in KINDS {
        let ram = Ram::of(make(kind, 4, if kind == Kind::Fat16 { 4200 } else { 600 }, 0));
        let mut v = volume(&ram);
        v.mount().unwrap();
        let f = v.open("/a", Mode::Replace).unwrap();
        v.write(f, &[1; 10000]).unwrap();
        ram.0.borrow_mut().gone = true;
        assert_eq!(v.sync(f), Err(Error::NoCard));
        assert_eq!(v.close(f), Err(Error::NoCard));
        assert_eq!(v.unmount(), Err(Error::NoCard));
        assert_eq!(v.open("/a", Mode::Read), Err(Error::NoCard));
        assert_eq!(v.mount(), Err(Error::NoCard));
        ram.0.borrow_mut().gone = false;
        v.mount().unwrap();
        assert_eq!(v.read(f, &mut [0]), Err(Error::Closed));
    }
}

#[test]
fn names() {
    for kind in KINDS {
        let ram = Ram::of(make(kind, 8, if kind == Kind::Fat16 { 4200 } else { 600 }, 0));
        let mut v = volume(&ram);
        v.mount().unwrap();
        for bad in ["a", "", "/a:b", "/a*", "/x\u{1}", "/..", "/...", "/ "] {
            assert_eq!(v.open(bad, Mode::Replace), Err(Error::BadName), "{bad:?}");
        }
        assert_eq!(v.open(&format!("/{}", "x".repeat(256)), Mode::Replace), Err(Error::BadName));
        assert_eq!(v.open("/no/file", Mode::Replace), Err(Error::NotFound));
        assert_eq!(v.remove("/"), Err(Error::Denied));
        // two hundred names with the same beginning have different short names (the checker looks)
        v.create_dir("/many").unwrap();
        for n in 0..200 {
            let f = v.open(&format!("/many/many names {n}.html"), Mode::CreateNew).unwrap();
            v.close(f).unwrap();
        }
        // by the short name too
        let mut e = Entry::EMPTY;
        if kind != Kind::ExFat {
            v.stat("/MANY/MANYNA~1.HTM", &mut e).unwrap();
            assert_eq!(e.name().collect::<String>(), "many names 0.html");
        }
        v.stat("//many/./MANY NAMES 199.HTML. ", &mut e).unwrap();
        v.stat("/", &mut e).unwrap();
        assert!(e.is_dir());
        assert_eq!(v.create_dir("/MANY"), Err(Error::Exists));
        assert_eq!(v.rename("/many", "/many/inside"), Err(Error::Denied));
        v.unmount().unwrap();
        assert_eq!(check(&ram.0.borrow(), false).unwrap().len(), 201);
    }
}

/// Whole rows in one transfer, seeks that do not read the whole FAT, small writes gathered.
#[test]
fn transfers() {
    for kind in [Kind::Fat32, Kind::ExFat] {
        let ram = Ram::of(make(kind, 64, 40000, 8192));
        let mut v = volume(&ram);
        v.mount().unwrap();
        let count = |what: &str| {
            let mut i = ram.0.borrow_mut();
            let n = (i.reads, i.writes, i.read_sectors, i.written_sectors);
            (i.reads, i.writes, i.read_sectors, i.written_sectors) = (0, 0, 0, 0);
            println!("{kind:?}: {what}: {} reads of {} sectors, {} writes of {}", n.0, n.2, n.1, n.3);
            n
        };
        let f = v.open("/video.avi", Mode::Replace).unwrap();
        count("open");
        let piece = vec![7u8; 1 << 20];
        for _ in 0..500 {
            v.write(f, &piece).unwrap();
        }
        assert!(count("500 writes of 1 MB").1 < 700);
        v.close(f).unwrap();
        assert!(count("close").1 < 12);
        let f = v.open("/video.avi", Mode::Read).unwrap();
        count("open");
        let mut out = vec![0u8; 1 << 20];
        v.seek(f, 499 << 20).unwrap();
        v.read(f, &mut out).unwrap();
        assert!(count("read at the end").0 < 40);
        let mut r = Rng(5);
        for _ in 0..100 {
            v.seek(f, r.below(499 << 20) as u64 & !511).unwrap();
            assert_eq!(v.read(f, &mut out[..32768]).unwrap(), 32768);
        }
        assert!(count("100 seeks and reads of 32 KB").0 <= 200);
        v.seek(f, 0).unwrap();
        for _ in 0..500 {
            v.read(f, &mut out).unwrap();
        }
        assert!(count("all of it").0 <= 501);
        v.close(f).unwrap();
        let f = v.open("/log.txt", Mode::Append).unwrap();
        count("open");
        for _ in 0..10000 {
            v.write(f, b"a line of about thirty bytes.\n").unwrap();
        }
        v.close(f).unwrap();
        assert!(count("10000 lines of 30 bytes").1 < 110);
    }
}

/// A file in as many pieces as it has clusters.
#[test]
fn fragments() {
    for kind in KINDS {
        let ram = Ram::of(make(kind, 1, if kind == Kind::Fat12 { 4000 } else { 4300 }, 0));
        let mut v = volume(&ram);
        v.mount().unwrap();
        // every second cluster is taken
        let (a, b) = (v.open("/a", Mode::Replace).unwrap(), v.open("/b", Mode::Replace).unwrap());
        let mut n = 0u32;
        while v.write(a, &[1; 512]).is_ok() && v.write(b, &[2; 512]).is_ok() {
            n += 1;
        }
        assert!(n > 1900, "{n}");
        v.close(a).unwrap();
        v.close(b).unwrap();
        v.remove("/a").unwrap();
        let c = v.open("/c", Mode::Replace).unwrap();
        for i in 0..1000u32 {
            v.write(c, &i.to_le_bytes().repeat(128)).unwrap();
        }
        let mut r = Rng(3);
        for _ in 0..3000 {
            let i = r.below(1000) as u32;
            v.seek(c, i as u64 * 512 + 4).unwrap();
            let mut out = [0; 1024];
            let got = v.read(c, &mut out).unwrap();
            assert_eq!(out[..4], i.to_le_bytes());
            if got == 1024 {
                assert_eq!(out[1020..], (i + 2).to_le_bytes());
            }
        }
        v.unmount().unwrap();
        check(&ram.0.borrow(), false).unwrap();
    }
}

#[test]
fn formatting() {
    const MB: u32 = 2048;
    for (sectors, kind) in [
        (1024, Format::Fat12),
        (4 * MB, Format::Fat12),
        (8 * MB, Format::Fat12),
        (16 * MB, Format::Fat12),
        (64 * MB, Format::Fat12),
        (65 * MB, Format::Fat16),
        (122 * MB + 77, Format::Fat16),
        (500 * MB, Format::Fat16),
        (1900 * MB, Format::Fat16),
        (2048 * MB, Format::Fat16),
        (2049 * MB, Format::Fat32),
        (3724 * MB, Format::Fat32),
        (15193 * MB, Format::Fat32),
        (60000 * MB, Format::Fat32),
        (u32::MAX, Format::Fat32),
    ] {
        let ram = Ram::new(sectors);
        // something that was there
        ram.0.borrow_mut().set(1, &[0x45; 512]);
        ram.0.borrow_mut().set(sectors - 1, &[0x45; 512]);
        let mut v = volume(&ram);
        assert_eq!(v.mount(), Err(Error::NoFilesystem));
        v.format().unwrap();
        assert_eq!(v.kind(), Format::None);
        v.mount().unwrap();
        assert_eq!(v.kind(), kind, "{sectors}");
        assert!(v.total_bytes() * 100 > sectors as u64 * 512 * 88, "{sectors}: {}", v.total_bytes());
        v.create_dir("/DCIM").unwrap();
        let f = v.open("/DCIM/a photo.jpg", Mode::CreateNew).unwrap();
        v.write(f, &[9; 77777]).unwrap();
        v.unmount().unwrap();
        // clusters on the card's blocks
        let i = ram.0.borrow();
        let (m, spc) = (i.get(0), v.cluster_bytes() / 512);
        let start = u32::from_le_bytes(m[454..458].try_into().unwrap());
        let b = i.get(start);
        let fat = match u16::from_le_bytes([b[22], b[23]]) {
            0 => u32::from_le_bytes(b[36..40].try_into().unwrap()),
            n => n as u32,
        };
        let data = start + u16::from_le_bytes([b[14], b[15]]) as u32 + 2 * fat + u16::from_le_bytes([b[17], b[18]]) as u32 / 16;
        assert_eq!(data % spc, 0, "{sectors}");
        if sectors < 4000 * MB {
            let tree = check(&i, false).unwrap();
            assert_eq!(tree["/DCIM/a photo.jpg"], Some(vec![9; 77777]));
        }
    }
}
