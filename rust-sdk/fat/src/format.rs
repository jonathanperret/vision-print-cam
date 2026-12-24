//! Making a volume, laid out as the SD Association's file system specification has it, so that clusters fall on the card's own blocks.
use crate::cache::{Fill, Kind, SECTOR};
use crate::table::{Fs, put};
use crate::{Disk, Error, Format};

const ROOT_SLOTS: u32 = 512;

impl<D: Disk, const LINES: usize> Fs<D, LINES> {
    /// One partition, of FAT12, FAT16, or FAT32 for a card of more than 2 GB. All that was on the disk is lost.
    pub fn format(&mut self) -> Result<(), Error> {
        self.format = Format::None;
        self.cache.reset();
        let disk = self.cache.end;
        if disk == 0 {
            return Err(Error::NoCard);
        }
        const MB: u32 = 2048;
        // sectors in a cluster, and what the first of them falls on a multiple of
        let (cluster, unit) = match disk.div_ceil(MB) {
            0 => return Err(Error::NoCard),
            1..=8 => (16, 16),
            9..=64 => (32, 32),
            65..=256 => (32, 64),
            257..=1024 => (32, 128),
            1025..=2048 => (64, 128),
            2049..=32768 => (64, 8192),
            _ => (128, 8192),
        };
        if disk < 1024 {
            return Err(Error::Denied);
        }
        let fat32 = disk > 2048 * MB;
        let (kind, start, reserved, length);
        let mut clusters: u32;
        if fat32 {
            start = unit;
            // the reserved sectors make up what is missing to a whole unit
            let (mut fat, mut spare) = (0, 32);
            loop {
                clusters = (disk - start - spare - 2 * fat) / cluster;
                let needed = (clusters + 2).div_ceil(128);
                if needed <= fat {
                    break;
                }
                fat = needed;
                spare = (32 + 2 * fat).next_multiple_of(unit) - 2 * fat;
            }
            (kind, reserved, length) = (Format::Fat32, spare, fat);
        } else {
            let guess = disk / cluster;
            let bits = if guess < 4085 + 32 { 12 } else { 16 };
            let most = if bits == 12 { 4084 - 16 } else { 65524 - 16 };
            let fat = ((guess.min(most) + 2) * bits).div_ceil(8 * SECTOR as u32);
            let before = 1 + 2 * fat + ROOT_SLOTS / 16;
            start = (before + 1).next_multiple_of(unit) - before;
            clusters = ((disk - start - before) / cluster).min(most);
            (kind, reserved, length) = (if bits == 12 { Format::Fat12 } else { Format::Fat16 }, 1, fat);
        }
        let before = reserved + 2 * length + if fat32 { 0 } else { ROOT_SLOTS / 16 };
        let total = before + clusters * cluster;

        // nothing to be found while it is under way
        self.cache.wipe(0, 34.min(disk))?;
        self.cache.disk.sync()?;
        self.cache.wipe(start, before + if fat32 { cluster } else { 0 })?;

        let mut b = [0; SECTOR];
        b[..11].copy_from_slice(b"\xeb\x58\x90MSWIN4.1");
        put(&mut b, 11, (SECTOR as u16).to_le_bytes());
        b[13] = cluster as u8;
        put(&mut b, 14, (reserved as u16).to_le_bytes());
        b[16] = 2;
        b[21] = 0xf8;
        put(&mut b, 24, 63u16.to_le_bytes());
        put(&mut b, 26, 255u16.to_le_bytes());
        put(&mut b, 28, start.to_le_bytes());
        if fat32 || total >= 65536 {
            put(&mut b, 32, total.to_le_bytes());
        } else {
            put(&mut b, 19, (total as u16).to_le_bytes());
        }
        let more = if fat32 {
            put(&mut b, 36, length.to_le_bytes());
            put(&mut b, 44, 2u32.to_le_bytes());
            put(&mut b, 48, 1u16.to_le_bytes());
            put(&mut b, 50, 6u16.to_le_bytes());
            64
        } else {
            b[1] = 0x3c;
            put(&mut b, 17, (ROOT_SLOTS as u16).to_le_bytes());
            put(&mut b, 22, (length as u16).to_le_bytes());
            36
        };
        b[more] = 0x80;
        b[more + 2] = 0x29;
        put(&mut b, more + 3, (self.now().packed() ^ disk.rotate_left(16)).to_le_bytes());
        b[more + 7..more + 18].copy_from_slice(b"NO NAME    ");
        b[more + 18..more + 26].copy_from_slice(match kind {
            Format::Fat12 => b"FAT12   ",
            Format::Fat16 => b"FAT16   ",
            _ => b"FAT32   ",
        });
        // the loop a computer that starts from it falls into
        b[more + 26..more + 28].copy_from_slice(&[0xeb, 0xfe]);
        put(&mut b, 510, [0x55, 0xaa]);

        for fat in [start + reserved, start + reserved + length] {
            let s = self.cache.sector_mut(fat, Fill::Zero, Kind::Data)?;
            match kind {
                Format::Fat12 => put(s, 0, [0xf8, 0xff, 0xff]),
                Format::Fat16 => put(s, 0, [0xf8, 0xff, 0xff, 0xff]),
                _ => put(s, 0, [0xf8, 0xff, 0xff, 0x0f, 0xff, 0xff, 0xff, 0x0f, 0xff, 0xff, 0xff, 0x0f]),
            }
        }
        if fat32 {
            for at in [start, start + 6] {
                self.cache.sector_mut(at, Fill::Zero, Kind::Table)?.copy_from_slice(&b);
                let s = self.cache.sector_mut(at + 1, Fill::Zero, Kind::Table)?;
                put(s, 0, *b"RRaA");
                put(s, 484, *b"rrAa");
                put(s, 488, (clusters - 1).to_le_bytes());
                put(s, 492, 3u32.to_le_bytes());
                put(s, 510, [0x55, 0xaa]);
                put(self.cache.sector_mut(at + 2, Fill::Zero, Kind::Table)?, 510, [0x55, 0xaa]);
            }
        } else {
            self.cache.sector_mut(start, Fill::Zero, Kind::Table)?.copy_from_slice(&b);
        }

        // cylinder, head and sector of the old days, at their end where they cannot say it
        let old = |sector: u32| {
            let cylinder = sector / (255 * 63);
            if cylinder > 1023 {
                return [254, 0xff, 0xff];
            }
            [(sector / 63 % 255) as u8, (sector % 63 + 1) as u8 | (cylinder >> 8 << 6) as u8, cylinder as u8]
        };
        let last = start + total - 1;
        let m = self.cache.sector_mut(0, Fill::Zero, Kind::Directory)?;
        put(m, 447, old(start));
        m[450] = match kind {
            Format::Fat12 => 1,
            Format::Fat16 if total < 65536 => 4,
            Format::Fat16 => 6,
            _ if last < 1024 * 255 * 63 => 0x0b,
            _ => 0x0c,
        };
        put(m, 451, old(last));
        put(m, 454, start.to_le_bytes());
        put(m, 458, total.to_le_bytes());
        put(m, 510, [0x55, 0xaa]);
        self.cache.sync()
    }
}
