//! Reading FAT16 and FAT32: folders, long names, files. Nothing is written. Whatever the card says is checked before it is used.
use crate::api::{Entry, Error, NAME_MAX};

/// One sector of 512 bytes.
pub type Block = [u32; 128];

pub trait Disk {
    fn sectors(&self) -> u32;
    /// Reads `count` sectors from `first` on, in order, and gives each to `sink` once.
    fn read(&mut self, first: u32, count: u32, sink: &mut dyn FnMut(&Block)) -> Result<(), Error>;
}

/// The mounted volume and the last sector read from its tables or folders.
pub struct Volume {
    fat: u32,
    data: u32,
    clusters: u32,
    /// Sectors per cluster, as a power of two.
    shift: u32,
    /// The root folder: its first cluster (FAT32), or 0 and the sectors it occupies (FAT16).
    root: u32,
    root_at: u32,
    root_sectors: u32,
    fat32: bool,
    /// The number of the sector in `block`, plus one; 0 for none.
    held: u32,
    block: Block,
}

const NONE: u32 = u32::MAX;

impl Volume {
    pub const EMPTY: Volume = Volume {
        fat: 0, data: 0, clusters: 0, shift: 0, root: 0, root_at: 0, root_sectors: 0, fat32: false, held: 0, block: [0; 128],
    };

    pub fn hold(&mut self, disk: &mut dyn Disk, sector: u32) -> Result<&Block, Error> {
        if self.held != sector + 1 {
            self.held = 0;
            let block = &mut self.block;
            disk.read(sector, 1, &mut |b| *block = *b)?;
            self.held = sector + 1;
        }
        Ok(&self.block)
    }
    fn b(&self, at: u32) -> u32 {
        self.block[(at >> 2 & 127) as usize] >> ((at & 3) * 8) & 0xff
    }
    fn w(&self, at: u32) -> u32 {
        self.b(at) | self.b(at + 1) << 8
    }
    fn l(&self, at: u32) -> u32 {
        self.w(at) | self.w(at + 2) << 16
    }

    pub fn mount(&mut self, disk: &mut dyn Disk) -> Result<(), Error> {
        self.held = 0;
        self.clusters = 0;
        // A volume that starts at sector 0, or one of the four partitions of the table there.
        if self.boot_sector(disk, 0)? {
            return Ok(());
        }
        for n in 0..4 {
            self.hold(disk, 0)?;
            if self.w(510) != 0xaa55 {
                break;
            }
            let (kind, start) = (self.b(446 + 16 * n + 4), self.l(446 + 16 * n + 8));
            if kind != 0 && start != 0 && start < disk.sectors() && self.boot_sector(disk, start)? {
                return Ok(());
            }
        }
        Err(Error::NoFilesystem)
    }

    /// Takes the volume that starts at `start`, if it is FAT16 or FAT32 and its parts fit in one another and in the card. (exFAT has 0
    /// where the bytes per sector are; FAT12 is told from FAT16 by the number of clusters, the only rule there is.)
    fn boot_sector(&mut self, disk: &mut dyn Disk, start: u32) -> Result<bool, Error> {
        self.hold(disk, start)?;
        let (spc, reserved, fats, root_entries) = (self.b(13), self.w(14), self.b(16), self.w(17));
        if self.w(510) != 0xaa55 || self.w(11) != 512 || !spc.is_power_of_two() || reserved == 0 || !(1..=2).contains(&fats) {
            return Ok(false);
        }
        let total = if self.w(19) != 0 { self.w(19) } else { self.l(32) };
        let per_fat = if self.w(22) != 0 { self.w(22) } else { self.l(36) };
        if total > disk.sectors() - start || per_fat == 0 || per_fat >= total >> (fats - 1) {
            return Ok(false);
        }
        let root_at = reserved + (per_fat << (fats - 1));
        let root_sectors = root_entries.div_ceil(16);
        let data = root_at + root_sectors;
        if data >= total {
            return Ok(false);
        }
        let shift = (0..8).find(|n| spc >> n == 1).unwrap_or(0);
        let clusters = (total - data) >> shift;
        let fat32 = clusters >= 65525;
        let per_sector = if fat32 { 7 } else { 8 };
        if clusters < 4085 || clusters >= 0x0fff_fff5 || (clusters + 1) >> per_sector >= per_fat {
            return Ok(false);
        }
        let root = if fat32 { self.l(44) & 0x0fff_ffff } else { 0 };
        if fat32 != (root_entries == 0) || fat32 != (self.w(22) == 0) || (fat32 && !(2..clusters + 2).contains(&root)) {
            return Ok(false);
        }
        (self.fat, self.data, self.clusters, self.shift) = (start + reserved, start + data, clusters, shift);
        (self.root, self.root_at, self.root_sectors, self.fat32) = (root, start + root_at, root_sectors, fat32);
        Ok(true)
    }

    fn cluster_at(&self, cluster: u32) -> Result<u32, Error> {
        if cluster < 2 || cluster - 2 >= self.clusters { Err(Error::Damaged) } else { Ok(self.data + ((cluster - 2) << self.shift)) }
    }

    /// What the table says comes after `cluster`: another cluster, or anything else at the end of the chain.
    fn after(&mut self, disk: &mut dyn Disk, cluster: u32) -> Result<u32, Error> {
        self.cluster_at(cluster)?;
        if self.fat32 {
            self.hold(disk, self.fat + (cluster >> 7))?;
            Ok(self.l((cluster & 127) * 4) & 0x0fff_ffff)
        } else {
            self.hold(disk, self.fat + (cluster >> 8))?;
            let n = self.w((cluster & 255) * 2);
            Ok(if n >= 0xfff8 { NONE } else { n })
        }
    }

    pub fn root(&self) -> u32 {
        self.root
    }
}

/// A file being read from its beginning to its end.
#[derive(Clone, Copy)]
pub struct File {
    cluster: u32,
    /// The next sector in that cluster.
    offset: u32,
    /// Sectors still to read.
    pub left: u32,
}

impl File {
    pub const EMPTY: File = File { cluster: 0, offset: 0, left: 0 };

    pub fn open(cluster: u32, size: u32) -> File {
        File { cluster, offset: 0, left: size.div_ceil(512) }
    }

    pub fn read_all(&mut self, volume: &mut Volume, disk: &mut dyn Disk, sink: &mut dyn FnMut(&Block)) -> Result<(), Error> {
        while self.left != 0 {
            self.read(volume, disk, u32::MAX, sink)?;
        }
        Ok(())
    }

    /// Reads up to `most` sectors that follow each other on the card.
    pub fn read(&mut self, volume: &mut Volume, disk: &mut dyn Disk, most: u32, sink: &mut dyn FnMut(&Block)) -> Result<(), Error> {
        let want = self.left.min(most);
        if want == 0 {
            return Ok(());
        }
        let first = volume.cluster_at(self.cluster)? + self.offset;
        // As far as the clusters follow each other; `next` is the one after `last`.
        let size = 1 << volume.shift;
        let (mut last, mut next) = (self.cluster, 0);
        let mut run = size - self.offset;
        while run < self.left {
            next = volume.after(disk, last)?;
            if run >= want || next != last + 1 {
                break;
            }
            last = next;
            run += size;
        }
        let count = want.min(run);
        disk.read(first, count, sink)?;
        self.left -= count;
        if count == run && self.left != 0 {
            volume.cluster_at(next)?;
            (self.cluster, self.offset) = (next, 0);
        } else {
            let at = self.offset + count;
            self.cluster += at >> volume.shift;
            self.offset = at & (size - 1);
        }
        Ok(())
    }
}

/// Going through a folder, one entry at a time.
pub struct Folder {
    /// 0: the root folder of a FAT16 volume, which is not made of clusters.
    cluster: u32,
    sector: u32,
    slot: u32,
    /// Sectors seen. A folder is at most 65536 entries of 32 bytes: more is a chain that goes round.
    seen: u32,
    /// The long name being put together: its parts come last one first, before the short entry.
    units: [u16; 260],
    parts: u32,
    missing: u32,
    sum: u32,
}

/// Where the 13 letters of a part are.
const LETTERS: [u8; 13] = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30];

impl Folder {
    pub const EMPTY: Folder = Folder { cluster: 0, sector: 0, slot: 0, seen: 0, units: [0; 260], parts: 0, missing: 0, sum: 0 };

    pub fn open(&mut self, cluster: u32) {
        (self.cluster, self.sector, self.slot, self.seen, self.parts) = (cluster, 0, 0, 0, 0);
    }

    /// The next file or folder, in `out`. Returns whether there was one.
    pub fn next(&mut self, volume: &mut Volume, disk: &mut dyn Disk, out: &mut Entry) -> Result<bool, Error> {
        loop {
            let sector = if self.cluster == 0 {
                if self.sector >= volume.root_sectors {
                    return Ok(false);
                }
                volume.root_at + self.sector
            } else {
                volume.cluster_at(self.cluster)? + self.sector
            };
            volume.hold(disk, sector)?;
            while self.slot < 16 {
                let at = self.slot * 32;
                let first = volume.b(at);
                if first == 0 {
                    return Ok(false); // and it stays there: nothing follows
                }
                self.slot += 1;
                let attributes = volume.b(at + 11);
                if first == 0xe5 {
                    self.parts = 0;
                } else if attributes & 0x3f == 0x0f {
                    self.part(volume, at);
                } else {
                    let named = attributes & 8 == 0 && first != b'.' as u32;
                    if named {
                        self.entry(volume, at, out);
                    }
                    self.parts = 0;
                    if named {
                        return Ok(true);
                    }
                }
            }
            (self.slot, self.sector, self.seen) = (0, self.sector + 1, self.seen + 1);
            if self.cluster != 0 && self.sector >> volume.shift != 0 {
                if self.seen >= 4096 {
                    return Err(Error::Damaged);
                }
                let next = volume.after(disk, self.cluster)?;
                if next >= 0x0fff_fff8 {
                    self.cluster = 0;
                    self.sector = NONE; // the end, also if asked again
                    return Ok(false);
                }
                volume.cluster_at(next)?; // 0 would mean the root folder
                (self.cluster, self.sector) = (next, 0);
            }
        }
    }

    /// One part of a long name. One that does not continue the previous ones spoils the name.
    fn part(&mut self, volume: &Volume, at: u32) {
        let (order, sum) = (volume.b(at), volume.b(at + 13));
        let n = order & 0x3f;
        if order & 0x40 != 0 {
            (self.parts, self.missing, self.sum) = (n, n, sum);
        }
        if self.parts == 0 || self.parts > 20 || n == 0 || n != self.missing || sum != self.sum || volume.b(at + 12) != 0 {
            self.parts = 0;
            return;
        }
        self.missing -= 1;
        let mut n = self.missing as usize * 13;
        for letter in &LETTERS {
            if let Some(unit) = self.units.get_mut(n) {
                *unit = volume.w(at + *letter as u32) as u16;
            }
            n += 1;
        }
    }

    /// The long name's length in units, if it is complete and belongs to the short name whose checksum is `sum`.
    fn long(&self, sum: u32) -> Option<usize> {
        if self.parts == 0 || self.missing != 0 || self.sum != sum {
            return None;
        }
        let all = self.parts as usize * 13;
        let length = self.units.iter().take(all).position(|u| *u == 0).unwrap_or(all);
        (length > all - 13 && length <= 255).then_some(length)
    }

    fn entry(&self, volume: &Volume, at: u32, out: &mut Entry) {
        let high = if volume.fat32 { volume.w(at + 20) << 16 } else { 0 };
        out.cluster = (high | volume.w(at + 26)) & 0x0fff_ffff;
        out.size = volume.l(at + 28);
        out.folder = volume.b(at + 11) & 0x10 != 0;

        // Windows marks a name that is all small letters in byte 12 instead of giving it a long name.
        let case = volume.b(at + 12);
        let (mut sum, mut n) = (0, 0);
        let mut name = Utf8 { to: &mut out.name, at: 0 };
        for i in 0..11 {
            let mut c = volume.b(at + i);
            sum = ((sum & 1) << 7) + (sum >> 1) + c & 0xff;
            if c == b' ' as u32 {
                continue;
            }
            if i == 0 && c == 5 {
                c = 0xe5;
            }
            for c in [if i >= 8 && n & 0x80 == 0 { b'.' as u32 } else { 0 }, c] {
                if c != 0 {
                    if let Some(to) = out.short.get_mut(n & 0x7f) {
                        *to = c as u8;
                    }
                    n += 1;
                    let small = case & if i < 8 { 8 } else { 16 } != 0 && (b'A' as u32..=b'Z' as u32).contains(&c);
                    // The other half of a short name's letters depends on the computer that wrote it.
                    name.put(if c >= 0x80 { 0xfffd } else if small { c + 32 } else { c });
                }
            }
            if i >= 8 {
                n |= 0x80; // the dot is there
            }
        }
        out.short_len = (n & 0x7f) as u8;
        if let Some(length) = self.long(sum) {
            name.at = 0;
            let mut units = self.units.iter().take(length).map(|u| *u as u32).peekable();
            while let Some(u) = units.next() {
                name.put(match (u, units.peek()) {
                    (0xd800..0xdc00, Some(&low @ 0xdc00..0xe000)) => {
                        units.next();
                        0x10000 + ((u - 0xd800) << 10) + (low - 0xdc00)
                    }
                    (0xd800..0xe000, _) => 0xfffd, // half a pair
                    _ => u,
                });
            }
        }
        out.name_len = name.at as u16;
    }

    /// Looks for a name in the folder at `cluster`: the long one or the short one, `A` and `a` being the same.
    pub fn find(&mut self, volume: &mut Volume, disk: &mut dyn Disk, cluster: u32, name: &[u8], out: &mut Entry) -> Result<(), Error> {
        self.open(cluster);
        while self.next(volume, disk, out)? {
            if same(&out.name, out.name_len as usize, name) || same(&out.short, out.short_len as usize, name) {
                return Ok(());
            }
        }
        Err(Error::NotFound)
    }
}

fn same(a: &[u8], length: usize, b: &[u8]) -> bool {
    let small = |c: Option<&u8>| c.map_or(0, |c| if c.is_ascii_uppercase() { c + 32 } else { *c });
    length == b.len() && (0..length).all(|n| small(a.get(n)) == small(b.get(n)))
}

struct Utf8<'a> {
    to: &'a mut [u8; NAME_MAX],
    at: usize,
}

impl Utf8<'_> {
    fn put(&mut self, c: u32) {
        let more = if c < 0x80 { 0 } else if c < 0x800 { 1 } else if c < 0x10000 { 2 } else { 3 };
        for i in (0..=more).rev() {
            let bits = c >> (6 * i);
            let byte = if i < more { 0x80 | bits & 0x3f } else if more == 0 { bits } else { 0xff00 >> (more + 1) & 0xff | bits };
            if let Some(to) = self.to.get_mut(self.at) {
                *to = byte as u8;
                self.at += 1;
            }
        }
    }
}
