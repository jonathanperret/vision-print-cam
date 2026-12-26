//! A disk in memory, volumes made in it, and a reader and checker of volumes that shares nothing with the library.
#![allow(dead_code)]
pub mod play;

use fat::{Disk, DiskError, Time, Volume};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

#[derive(Default)]
pub struct Image {
    pub sectors: u32,
    pages: HashMap<u32, Box<[u8; 65536]>>,
    /// Transfers so far, and sectors.
    pub reads: usize,
    pub writes: usize,
    pub read_sectors: usize,
    pub written_sectors: usize,
    /// Writes that still work before the power goes.
    pub power: Option<usize>,
    pub gone: bool,
}
impl Image {
    pub fn get(&self, sector: u32) -> [u8; 512] {
        let mut b = [0; 512];
        if let Some(p) = self.pages.get(&(sector / 128)) {
            b.copy_from_slice(&p[sector as usize % 128 * 512..][..512]);
        }
        b
    }
    pub fn set(&mut self, sector: u32, b: &[u8]) {
        assert!(sector < self.sectors);
        if b.iter().all(|&b| b == 0) && !self.pages.contains_key(&(sector / 128)) {
            return;
        }
        let p = self.pages.entry(sector / 128).or_insert_with(|| Box::new([0; 65536]));
        p[sector as usize % 128 * 512..][..b.len()].copy_from_slice(b);
    }
    pub fn copy(&self) -> Image {
        Image { sectors: self.sectors, pages: self.pages.clone(), ..Image::default() }
    }
    pub fn save(&self, path: &std::path::Path) {
        self.save_part(path, 0, self.sectors);
    }
    /// Some of the sectors, as a file of their own. What was never written stays a hole in it.
    pub fn save_part(&self, path: &std::path::Path, start: u32, sectors: u32) {
        use std::os::unix::fs::FileExt;
        let f = std::fs::File::create(path).unwrap();
        let (start, end) = (start as u64 * 512, (start + sectors) as u64 * 512);
        f.set_len(end - start).unwrap();
        for (n, p) in &self.pages {
            let at = *n as u64 * 65536;
            let (from, to) = (at.max(start), (at + 65536).min(end));
            if from < to {
                f.write_all_at(&p[(from - at) as usize..(to - at) as usize], from - start).unwrap();
            }
        }
    }
    pub fn load(path: &std::path::Path) -> Image {
        let b = std::fs::read(path).unwrap();
        let mut i = Image { sectors: (b.len() / 512) as u32, ..Image::default() };
        for (n, s) in b.chunks_exact(512).enumerate() {
            i.set(n as u32, s);
        }
        i
    }
}
#[derive(Clone)]
pub struct Ram(pub Rc<RefCell<Image>>);
impl Ram {
    pub fn new(sectors: u32) -> Ram {
        Ram(Rc::new(RefCell::new(Image { sectors, ..Image::default() })))
    }
    pub fn of(i: Image) -> Ram {
        Ram(Rc::new(RefCell::new(i)))
    }
}
impl Disk for Ram {
    fn sectors(&self) -> u32 {
        self.0.borrow().sectors
    }
    fn read(&mut self, sector: u32, to: &mut [u8]) -> Result<(), DiskError> {
        let mut i = self.0.borrow_mut();
        assert!(!to.is_empty() && to.len() % 512 == 0, "odd read");
        assert!(sector as usize + to.len() / 512 <= i.sectors as usize, "read outside the disk");
        if i.gone {
            return Err(DiskError::Gone);
        }
        i.reads += 1;
        i.read_sectors += to.len() / 512;
        for (n, s) in to.chunks_exact_mut(512).enumerate() {
            s.copy_from_slice(&i.get(sector + n as u32));
        }
        Ok(())
    }
    fn write(&mut self, sector: u32, from: &[u8]) -> Result<(), DiskError> {
        let mut i = self.0.borrow_mut();
        assert!(!from.is_empty() && from.len() % 512 == 0, "odd write");
        assert!(sector as usize + from.len() / 512 <= i.sectors as usize, "write outside the disk");
        if i.gone {
            return Err(DiskError::Gone);
        }
        i.writes += 1;
        i.written_sectors += from.len() / 512;
        for (n, s) in from.chunks_exact(512).enumerate() {
            if let Some(left) = &mut i.power {
                if *left == 0 {
                    i.gone = true;
                    return Err(DiskError::Gone);
                }
                *left -= 1;
            }
            i.set(sector + n as u32, s);
        }
        Ok(())
    }
    fn sync(&mut self) -> Result<(), DiskError> {
        if self.0.borrow().gone { Err(DiskError::Gone) } else { Ok(()) }
    }
}

pub type Vol = Volume<Ram, 4, 6>;
pub fn clock() -> Time {
    Time { year: 2026, month: 12, day: 24, hour: 13, minute: 14, second: 16 }
}
pub fn volume(ram: &Ram) -> Vol {
    let mut v = Vol::new(ram.clone());
    v.set_clock(clock);
    v
}

fn put(b: &mut [u8], at: usize, v: &[u8]) {
    b[at..at + v.len()].copy_from_slice(v);
}
fn p16(b: &mut [u8], at: usize, v: usize) {
    put(b, at, &(v as u16).to_le_bytes());
}
fn p32(b: &mut [u8], at: usize, v: usize) {
    put(b, at, &(v as u32).to_le_bytes());
}
fn g16(b: &[u8], at: usize) -> usize {
    b[at] as usize | (b[at + 1] as usize) << 8
}
fn g32(b: &[u8], at: usize) -> usize {
    g16(b, at) | g16(b, at + 2) << 16
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Fat12,
    Fat16,
    Fat32,
    ExFat,
}
pub const KINDS: [Kind; 4] = [Kind::Fat12, Kind::Fat16, Kind::Fat32, Kind::ExFat];

/// A volume of `clusters` clusters of `spc` sectors, behind an MBR if `start` is not 0.
pub fn make(kind: Kind, spc: usize, clusters: usize, start: usize) -> Image {
    if kind == Kind::ExFat {
        return make_exfat(spc, clusters, start);
    }
    let bits = match kind {
        Kind::Fat12 => 12,
        Kind::Fat16 => 16,
        _ => 32,
    };
    let fat = ((clusters + 2) * bits).div_ceil(4096);
    let (reserved, root) = if bits == 32 { (32, 0) } else { (1, 32) };
    let total = reserved + 2 * fat + root + clusters * spc;
    let mut i = Image { sectors: (start + total) as u32, ..Image::default() };
    let mut b = [0u8; 512];
    put(&mut b, 0, b"\xeb\x58\x90TESTDISK");
    p16(&mut b, 11, 512);
    b[13] = spc as u8;
    p16(&mut b, 14, reserved);
    b[16] = 2;
    p16(&mut b, 17, root * 16);
    b[21] = 0xf8;
    p16(&mut b, 24, 63);
    p16(&mut b, 26, 255);
    p32(&mut b, 28, start);
    p32(&mut b, 32, total);
    let more = if bits == 32 {
        p32(&mut b, 36, fat);
        p32(&mut b, 44, 2);
        p16(&mut b, 48, 1);
        p16(&mut b, 50, 6);
        64
    } else {
        p16(&mut b, 22, fat);
        36
    };
    put(&mut b, more, &[0x80, 0, 0x29, 1, 2, 3, 4]);
    put(&mut b, more + 7, b"NO NAME    FAT     ");
    put(&mut b, 510, &[0x55, 0xaa]);
    i.set(start as u32, &b);
    if bits == 32 {
        i.set(start as u32 + 6, &b);
        let mut s = [0u8; 512];
        put(&mut s, 0, b"RRaA");
        put(&mut s, 484, b"rrAa");
        p32(&mut s, 488, clusters - 1);
        p32(&mut s, 492, 3);
        put(&mut s, 510, &[0x55, 0xaa]);
        i.set(start as u32 + 1, &s);
        i.set(start as u32 + 7, &s);
    }
    let mut s = [0u8; 512];
    match bits {
        12 => put(&mut s, 0, &[0xf8, 0xff, 0xff]),
        16 => put(&mut s, 0, &[0xf8, 0xff, 0xff, 0xff]),
        _ => put(&mut s, 0, &[0xf8, 0xff, 0xff, 0x0f, 0xff, 0xff, 0xff, 0x0f, 0xff, 0xff, 0xff, 0x0f]),
    }
    i.set((start + reserved) as u32, &s);
    i.set((start + reserved + fat) as u32, &s);
    partition(&mut i, start, total, if bits == 32 { 0x0c } else { 6 });
    i
}
fn partition(i: &mut Image, start: usize, total: usize, kind: u8) {
    if start > 0 {
        let mut m = [0u8; 512];
        m[446 + 16 + 4] = kind; // the second place, for a change
        p32(&mut m, 446 + 16 + 8, start);
        p32(&mut m, 446 + 16 + 12, total);
        put(&mut m, 510, &[0x55, 0xaa]);
        i.set(0, &m);
    }
}

fn capital(c: u16) -> u16 {
    let Some(ch) = char::from_u32(c as u32) else { return c };
    let mut u = ch.to_uppercase();
    match (u.next(), u.next()) {
        (Some(x), None) if (x as u32) < 0x10000 => x as u16,
        _ => c,
    }
}
fn make_exfat(spc: usize, clusters: usize, start: usize) -> Image {
    let fat = (clusters + 2).div_ceil(128);
    let heap = (24 + fat).next_multiple_of(spc);
    let total = heap + clusters * spc;
    let mut i = Image { sectors: (start + total) as u32, ..Image::default() };
    let cluster = spc * 512;
    let bitmap = clusters.div_ceil(8);
    let mut table = Vec::new();
    let mut c = 0u32;
    while c < 0x10000 {
        let same = (c..0x10000).take_while(|&c| capital(c as u16) as u32 == c).count() as u32;
        if same > 2 || c + same == 0x10000 {
            table.extend([0xffff, same as u16]);
            c += same;
        } else {
            table.push(capital(c as u16));
            c += 1;
        }
    }
    let table: Vec<u8> = table.iter().flat_map(|u| u.to_le_bytes()).collect();
    let (b_n, t_n) = (bitmap.div_ceil(cluster), table.len().div_ceil(cluster));
    let root = 2 + b_n + t_n;
    let used = b_n + t_n + 1;
    let at = |c: usize| (start + heap + (c - 2) * spc) as u32;
    let mut entries = vec![0xfffffff8u32, u32::MAX];
    for n in [b_n, t_n, 1] {
        for k in 0..n {
            entries.push(if k + 1 == n { u32::MAX } else { entries.len() as u32 + 1 });
        }
    }
    let raw: Vec<u8> = entries.iter().flat_map(|e| e.to_le_bytes()).collect();
    let write = |i: &mut Image, sector: u32, data: &[u8]| {
        for (n, s) in data.chunks(512).enumerate() {
            i.set(sector + n as u32, s);
        }
    };
    write(&mut i, start as u32 + 24, &raw);
    let bits: Vec<u8> = (0..bitmap).map(|n| (0..8).filter(|b| n * 8 + b < used).fold(0, |v, b| v | 1 << b)).collect();
    write(&mut i, at(2), &bits);
    write(&mut i, at(2 + b_n), &table);
    let mut r = [0u8; 96];
    r[0] = 0x03; // no label
    r[32] = 0x81;
    p32(&mut r, 32 + 20, 2);
    p32(&mut r, 32 + 24, bitmap);
    r[64] = 0x82;
    p32(&mut r, 64 + 4, table.iter().fold(0u32, |s, &b| s.rotate_right(1).wrapping_add(b as u32)) as usize);
    p32(&mut r, 64 + 20, 2 + b_n);
    p32(&mut r, 64 + 24, table.len());
    write(&mut i, at(root), &r);
    let mut b = vec![0u8; 512 * 11];
    put(&mut b, 0, b"\xeb\x76\x90EXFAT   ");
    p32(&mut b, 64, start);
    p32(&mut b, 72, total);
    p32(&mut b, 80, 24);
    p32(&mut b, 84, fat);
    p32(&mut b, 88, heap);
    p32(&mut b, 92, clusters);
    p32(&mut b, 96, root);
    p32(&mut b, 100, 0x12345678);
    p16(&mut b, 104, 0x100);
    (b[108], b[109], b[110], b[111], b[112]) = (9, spc.trailing_zeros() as u8, 1, 0x80, 0xff);
    for s in 0..9 {
        put(&mut b, s * 512 + 510, &[0x55, 0xaa]);
    }
    let sum = b.iter().enumerate().filter(|(n, _)| ![106, 107, 112].contains(n)).fold(0u32, |s, (_, &b)| s.rotate_right(1).wrapping_add(b as u32));
    b.extend(std::iter::repeat_n(sum.to_le_bytes(), 128).flatten());
    write(&mut i, start as u32, &b);
    write(&mut i, start as u32 + 12, &b);
    partition(&mut i, start, total, 7);
    i
}

/// What a volume holds, by paths; a directory has `None`.
pub type Tree = BTreeMap<String, Option<Vec<u8>>>;

/// Reads the whole volume and checks it: chains, clusters used twice or lost (unless `lost`), sums, both FATs the same, the free count.
pub fn check(i: &Image, lost: bool) -> Result<Tree, String> {
    let m = i.get(0);
    let mut start = 0;
    if m[0] != 0xeb {
        start = (0..4).map(|n| &m[446 + 16 * n..]).find(|p| p[4] != 0).map(|p| g32(p, 8)).ok_or("no partition")?;
    }
    let mut c = Checker::new(i, start, lost)?;
    let mut tree = Tree::new();
    let root = c.root.clone();
    c.dir("", &root, &mut tree)?;
    c.finish()?;
    Ok(tree)
}
struct Checker<'a> {
    i: &'a Image,
    lost: bool,
    ex: bool,
    bits: usize,
    spc: usize,
    clusters: usize,
    data: usize,
    fat: Vec<u8>,
    used: Vec<bool>,
    root: Vec<u8>,
    bitmap: Vec<u8>,
    upper: Vec<u16>,
    free: Option<usize>,
}
impl Checker<'_> {
    fn new(i: &Image, start: usize, lost: bool) -> Result<Checker<'_>, String> {
        let b = i.get(start as u32);
        let area = |at: usize, n: usize| (at..at + n).flat_map(|s| i.get(s as u32)).collect::<Vec<u8>>();
        let ex = b[3..8] == *b"EXFAT";
        let mut c = Checker { i, lost, ex, bits: 32, spc: 0, clusters: 0, data: 0, fat: vec![], used: vec![], root: vec![], bitmap: vec![], upper: vec![], free: None };
        if ex {
            c.spc = 1 << b[109];
            c.clusters = g32(&b, 92);
            c.data = start + g32(&b, 88);
            c.fat = area(start + g32(&b, 80), g32(&b, 84));
            c.used = vec![false; c.clusters + 2];
            c.root = c.chain(g32(&b, 96), None, usize::MAX)?;
            for e in c.root.clone().chunks(32) {
                if e[0] == 0x81 {
                    c.bitmap = c.chain(g32(e, 20), None, g32(e, 24))?;
                } else if e[0] == 0x82 {
                    let t = c.chain(g32(e, 20), None, g32(e, 24))?;
                    let mut k = 0;
                    while k < t.len() {
                        let v = g16(&t, k) as u16;
                        k += 2;
                        if v == 0xffff && k < t.len() {
                            for _ in 0..g16(&t, k) {
                                c.upper.push(c.upper.len() as u16);
                            }
                            k += 2;
                        } else {
                            c.upper.push(v);
                        }
                    }
                }
            }
        } else {
            let (reserved, slots) = (g16(&b, 14), g16(&b, 17));
            let n = if g16(&b, 22) > 0 { g16(&b, 22) } else { g32(&b, 36) };
            let total = if g16(&b, 19) > 0 { g16(&b, 19) } else { g32(&b, 32) };
            c.spc = b[13] as usize;
            c.fat = area(start + reserved, n);
            if c.fat != area(start + reserved + n, n) {
                return Err("the two FATs differ".into());
            }
            c.data = start + reserved + 2 * n + slots / 16;
            c.clusters = (total - (c.data - start)) / c.spc;
            c.bits = if slots == 0 { 32 } else if c.clusters < 4085 { 12 } else { 16 };
            c.used = vec![false; c.clusters + 2];
            if slots > 0 {
                c.root = area(c.data - slots / 16, slots / 16);
            } else {
                c.root = c.chain(g32(&b, 44), None, usize::MAX)?;
                c.free = Some(g32(&i.get(start as u32 + g16(&b, 48) as u32), 488)).filter(|&f| f != 0xffff_ffff);
            }
        }
        Ok(c)
    }
    fn entry(&self, n: usize) -> usize {
        match self.bits {
            12 => g16(&self.fat, n * 3 / 2) >> (4 * (n & 1)) & 0xfff,
            16 => g16(&self.fat, n * 2),
            _ => g32(&self.fat, n * 4) & if self.ex { 0xffff_ffff } else { 0x0fff_ffff },
        }
    }
    /// A chain's content; `row`: so many clusters in a row.
    fn chain(&mut self, first: usize, row: Option<usize>, length: usize) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        let (mut n, mut count) = (first, 0);
        loop {
            if n < 2 || n >= self.clusters + 2 {
                return Err(format!("cluster {n} in a chain from {first}"));
            }
            if self.used[n] {
                return Err(format!("cluster {n} used twice"));
            }
            self.used[n] = true;
            for s in 0..self.spc {
                out.extend(self.i.get((self.data + (n - 2) * self.spc + s) as u32));
            }
            count += 1;
            if let Some(row) = row {
                if count >= row {
                    break;
                }
                n += 1;
            } else {
                let next = self.entry(n);
                if next >= if self.ex { 0xffff_fff8 } else { (1 << self.bits.min(28)) - 8 } {
                    break;
                }
                n = next;
            }
        }
        if length != usize::MAX {
            let need = length.div_ceil(self.spc * 512);
            if count < need || count > need && !self.lost {
                return Err(format!("{count} clusters from {first} for {length} bytes"));
            }
            out.truncate(length);
        }
        Ok(out)
    }
    fn dir(&mut self, path: &str, d: &[u8], tree: &mut Tree) -> Result<(), String> {
        let mut long: Vec<(u8, u8, Vec<u16>)> = Vec::new();
        let mut shorts = std::collections::HashSet::new();
        let mut names = std::collections::HashSet::new();
        let mut at = 0;
        while at < d.len() {
            let e = &d[at..at + 32];
            at += 32;
            if e[0] == 0 {
                break;
            }
            let (name, is_dir, first, size, row);
            if self.ex {
                if e[0] != 0x85 {
                    if e[0] & 0x80 != 0 && ![0x81, 0x82, 0x83].contains(&e[0]) {
                        return Err(format!("{path}: stray slot {:02x}", e[0]));
                    }
                    continue;
                }
                let n = e[1] as usize + 1;
                let set = &d[at - 32..at + 32 * (n - 1)];
                at += 32 * (n - 1);
                let sum = set.iter().enumerate().filter(|(k, _)| *k != 2 && *k != 3).fold(0u16, |s, (_, &b)| s.rotate_right(1).wrapping_add(b as u16));
                if sum as usize != g16(set, 2) {
                    return Err(format!("{path}: sum of a set"));
                }
                let length = set[35] as usize;
                if n != 2 + length.div_ceil(15) || set[32] != 0xc0 {
                    return Err(format!("{path}: a set's size"));
                }
                let units: Vec<u16> = (0..length).map(|k| g16(set, 64 + k / 15 * 32 + 2 + k % 15 * 2) as u16).collect();
                let hash = units.iter().flat_map(|&u| self.upper[u as usize].to_le_bytes()).fold(0u16, |h, b| h.rotate_right(1).wrapping_add(b as u16));
                if hash as usize != g16(set, 36) {
                    return Err(format!("{path}: a name's hash"));
                }
                name = String::from_utf16(&units).unwrap();
                is_dir = set[4] & 16 != 0;
                first = g32(set, 52);
                size = g32(set, 56);
                let valid = g32(set, 40);
                if valid > size || is_dir && valid != size {
                    return Err(format!("{path}/{name}: valid length"));
                }
                row = (set[33] & 2 != 0).then(|| size.div_ceil(self.spc * 512));
                if !is_dir {
                    let mut data = if first == 0 && size == 0 { vec![] } else { self.chain(first, row, size)? };
                    data[valid..].fill(0);
                    tree.insert(format!("{path}/{name}"), Some(data));
                    if !names.insert(name.to_uppercase()) {
                        return Err(format!("{path}/{name} twice"));
                    }
                    continue;
                }
            } else {
                if e[0] == 0xe5 {
                    if !long.is_empty() && !self.lost {
                        return Err(format!("{path}: orphan long name"));
                    }
                    long.clear();
                    continue;
                }
                if e[11] == 15 {
                    if e[0] & 0x40 != 0 {
                        long.clear();
                    }
                    let u = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30].map(|k| g16(e, k) as u16);
                    long.push((e[0] & 0x3f, e[13], u.to_vec()));
                    continue;
                }
                if e[11] & 8 != 0 {
                    continue;
                }
                let base = String::from_utf8_lossy(&e[..8]).trim_end().to_string();
                let extension = String::from_utf8_lossy(&e[8..11]).trim_end().to_string();
                let (mut b, mut x) = (base.clone(), extension.clone());
                if e[12] & 8 != 0 {
                    b = b.to_lowercase();
                }
                if e[12] & 16 != 0 {
                    x = x.to_lowercase();
                }
                let short = if x.is_empty() { b } else { format!("{b}.{x}") };
                if !shorts.insert(e[..11].to_vec()) {
                    return Err(format!("{path}: short name {short} twice"));
                }
                name = if long.is_empty() {
                    short.clone()
                } else {
                    let sum = e[..11].iter().fold(0u8, |s, &b| s.rotate_right(1).wrapping_add(b));
                    let n = long.len();
                    if long.iter().enumerate().any(|(k, l)| l.1 != sum || l.0 as usize != n - k) {
                        return Err(format!("{path}: long name of {short}"));
                    }
                    let units: Vec<u16> = long.iter().rev().flat_map(|l| l.2.clone()).take_while(|&u| u != 0).collect();
                    long.clear();
                    String::from_utf16(&units).unwrap()
                };
                is_dir = e[11] & 16 != 0;
                first = g16(e, 26) | if self.bits == 32 { g16(e, 20) << 16 } else { 0 };
                size = g32(e, 28);
                row = None;
                if e[0] == b'.' {
                    continue;
                }
                if !is_dir {
                    let data = if first == 0 && size == 0 { vec![] } else { self.chain(first, None, size)? };
                    tree.insert(format!("{path}/{name}"), Some(data));
                    if !names.insert(name.to_uppercase()) {
                        return Err(format!("{path}/{name} twice"));
                    }
                    continue;
                }
            }
            if !names.insert(name.to_uppercase()) {
                return Err(format!("{path}/{name} twice"));
            }
            let sub = self.chain(first, row, if self.ex { size } else { usize::MAX })?;
            tree.insert(format!("{path}/{name}"), None);
            self.dir(&format!("{path}/{name}"), &sub, tree)?;
        }
        Ok(())
    }
    fn finish(&self) -> Result<(), String> {
        let mut free = 0;
        for n in 2..self.clusters + 2 {
            let taken = if self.ex { self.bitmap[(n - 2) / 8] >> ((n - 2) % 8) & 1 != 0 } else { self.entry(n) != 0 };
            free += !taken as usize;
            if self.used[n] && !taken {
                return Err(format!("cluster {n} used but free"));
            }
            if taken && !self.used[n] && !self.lost {
                return Err(format!("cluster {n} lost"));
            }
        }
        if let Some(f) = self.free
            && f != free
            && !self.lost
        {
            return Err(format!("free count {f}, not {free}"));
        }
        Ok(())
    }
}
