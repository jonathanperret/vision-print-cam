//! With another FAT library, the crate fatfs: volumes it makes, we use and it reads; volumes we make, it reads. In memory, the same on every
//! system. It reads an emoji in a name but makes none. It has no exFAT: that format has only the reader and checker of `common`, in volumes.rs.
mod common;
use common::{play::play, *};
use fat::{Entry, Mode};
use fatfs::{FatType, FileSystem, FormatVolumeOptions, FsOptions};
use std::io::{Read, Result, Seek, SeekFrom, Write};

/// A volume on the disk as a file: from sector `start` to the end.
struct Bytes {
    ram: Ram,
    start: u32,
    at: u64,
}
impl Bytes {
    fn new(ram: &Ram, start: u32) -> Bytes {
        Bytes { ram: ram.clone(), start, at: 0 }
    }
    /// The sector it is at, the byte in it, and how many of `wanted` are left there.
    fn place(&self, wanted: usize) -> (u32, usize, usize) {
        let (sector, byte) = (self.start + (self.at / 512) as u32, (self.at % 512) as usize);
        let sectors = self.ram.0.borrow().sectors;
        (sector, byte, if sector < sectors { wanted.min(512 - byte) } else { 0 })
    }
}
impl Read for Bytes {
    fn read(&mut self, to: &mut [u8]) -> Result<usize> {
        let (sector, byte, n) = self.place(to.len());
        to[..n].copy_from_slice(&self.ram.0.borrow().get(sector)[byte..byte + n]);
        self.at += n as u64;
        Ok(n)
    }
}
impl Write for Bytes {
    fn write(&mut self, from: &[u8]) -> Result<usize> {
        let (sector, byte, n) = self.place(from.len());
        if n > 0 {
            let mut i = self.ram.0.borrow_mut();
            let mut b = i.get(sector);
            b[byte..byte + n].copy_from_slice(&from[..n]);
            i.set(sector, &b);
        }
        self.at += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}
impl Seek for Bytes {
    fn seek(&mut self, to: SeekFrom) -> Result<u64> {
        let size = (self.ram.0.borrow().sectors - self.start) as i64 * 512;
        self.at = match to {
            SeekFrom::Start(n) => n,
            SeekFrom::Current(n) => (self.at as i64 + n) as u64,
            SeekFrom::End(n) => (size + n) as u64,
        };
        Ok(self.at)
    }
}

fn open(ram: &Ram, start: u32) -> FileSystem<Bytes> {
    FileSystem::new(Bytes::new(ram, start), FsOptions::new()).unwrap()
}
fn collect(from: &fatfs::Dir<Bytes>, under: &str, tree: &mut Tree) {
    for e in from.iter().map(|e| e.unwrap()).filter(|e| ![".", ".."].contains(&e.file_name().as_str())) {
        let path = format!("{under}/{}", e.file_name());
        if e.is_dir() {
            collect(&e.to_dir(), &path, tree);
            tree.insert(path, None);
        } else {
            let mut b = Vec::new();
            e.to_file().read_to_end(&mut b).unwrap();
            assert_eq!(b.len() as u64, e.len(), "{path}");
            tree.insert(path, Some(b));
        }
    }
}
/// It finds what our own checker does: the same names, folders and contents.
fn same(ram: &Ram, start: u32) {
    let ours = check(&ram.0.borrow(), false).unwrap();
    let mut theirs = Tree::new();
    collect(&open(ram, start).root_dir(), "", &mut theirs);
    assert!(ours.keys().eq(theirs.keys()), "{:?}\n{:?}", ours.keys(), theirs.keys());
    for (name, bytes) in &ours {
        assert!(*bytes == theirs[name], "{name}");
    }
}

#[test]
fn volumes_it_makes() {
    for (n, (kind, sectors, cluster)) in [(Kind::Fat12, 8 << 11, 2048), (Kind::Fat16, 64 << 11, 2048), (Kind::Fat32, 64 << 11, 512)].into_iter().enumerate() {
        let ram = Ram::new(sectors);
        let fat = [FatType::Fat12, FatType::Fat16, FatType::Fat32][n];
        fatfs::format_volume(Bytes::new(&ram, 0), FormatVolumeOptions::new().fat_type(fat).bytes_per_cluster(cluster).volume_label(*b"TEST       ")).unwrap();
        play(&ram, kind, 50 + n as u64, 700);
        same(&ram, 0);

        // used by it, read by us
        let fs = open(&ram, 0);
        assert_eq!(fs.fat_type(), fat);
        let folder = fs.root_dir().create_dir("From outside").unwrap();
        for k in 0..60 {
            folder.create_file(&format!("file {k} éà.txt")).unwrap().write_all(&vec![k as u8; k * 333]).unwrap();
            folder.create_file(&format!("S{k}.TXT")).unwrap().write_all(b"short").unwrap();
        }
        drop(folder);
        fs.unmount().unwrap();
        let mut v = volume(&ram);
        v.mount().unwrap();
        let mut e = Entry::EMPTY;
        for k in 0..60 {
            let f = v.open(&format!("/from OUTSIDE/FILE {k} ÉÀ.txt"), Mode::Read).unwrap();
            let mut b = vec![0; 30000];
            let n = v.read(f, &mut b).unwrap();
            assert!(b[..n] == vec![k as u8; k * 333]);
            v.close(f).unwrap();
            v.stat(&format!("/From outside/s{k}.txt"), &mut e).unwrap();
            if k % 2 == 0 {
                v.remove(&format!("/From outside/s{k}.txt")).unwrap();
            }
        }

        // more by us, read by it
        let f = v.open("/From outside/ours.txt", Mode::CreateNew).unwrap();
        v.write(f, &[b'o'; 123456]).unwrap();
        v.unmount().unwrap();
        same(&ram, 0);
        let fs = open(&ram, 0);
        let folder = fs.root_dir().open_dir("From outside").unwrap();
        let time = folder.iter().map(|e| e.unwrap()).find(|e| e.file_name() == "ours.txt").unwrap().modified();
        let (d, t) = (time.date, time.time);
        assert_eq!((d.year, d.month, d.day, t.hour, t.min, t.sec), (2026, 12, 24, 13, 14, 16));
    }
}

#[test]
fn volumes_made_here() {
    for (kind, spc, clusters) in [(Kind::Fat12, 2, 3000), (Kind::Fat16, 1, 9000), (Kind::Fat32, 1, 70000)] {
        for seed in 1..=3 {
            let ram = Ram::of(make(kind, spc, clusters, 0));
            same(&ram, 0);
            play(&ram, kind, 70 + seed, 900);
            same(&ram, 0);
        }
    }
}

#[test]
fn formatted_here() {
    for (n, megabytes) in [4, 60, 122, 1900, 3724, 15193].into_iter().enumerate() {
        let ram = Ram::new(megabytes * 2048);
        volume(&ram).format().unwrap();
        let kind = [Kind::Fat12, Kind::Fat16, Kind::Fat32][if megabytes <= 64 { 0 } else if megabytes <= 2048 { 1 } else { 2 }];
        let table = ram.0.borrow().get(0);
        let entry = table[446..510].chunks(16).find(|p| p[4] != 0).unwrap();
        let start = u32::from_le_bytes(entry[8..12].try_into().unwrap());
        same(&ram, start);
        play(&ram, kind, 90 + n as u64, 300);
        same(&ram, start);
    }
}
