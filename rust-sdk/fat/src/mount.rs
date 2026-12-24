//! Finding a volume on the disk: the whole of it, or a partition of an MBR or a GPT.
use crate::cache::{Fill, SECTOR};
use crate::table::{Fs, u16_at, u32_at, u64_at};
use crate::{Disk, Error, Format};

fn signed(b: &[u8]) -> bool {
    b[510] == 0x55 && b[511] == 0xaa
}

impl<D: Disk, const LINES: usize> Fs<D, LINES> {
    fn boot_sector(&mut self, at: u32) -> Result<[u8; SECTOR], Error> {
        let mut b = [0; SECTOR];
        b.copy_from_slice(self.cache.sector(at, Fill::One)?);
        Ok(b)
    }

    pub fn mount(&mut self) -> Result<(), Error> {
        self.format = Format::None;
        self.cache.reset();
        let disk = self.cache.end;
        if disk == 0 {
            return Err(Error::NoCard);
        }
        let first = self.boot_sector(0)?;
        if self.try_volume(0, &first)? {
            return Ok(());
        }
        if !signed(&first) {
            return Err(Error::NoFilesystem);
        }
        for p in first[446..510].chunks_exact(16) {
            match (p[4], u32_at(p, 8)) {
                (0, _) => {}
                (0xee, _) => return self.mount_gpt(),
                (_, at) if at > 0 && at < disk => {
                    let b = self.boot_sector(at)?;
                    if self.try_volume(at, &b)? {
                        return Ok(());
                    }
                }
                _ => {}
            }
        }
        Err(Error::NoFilesystem)
    }
    fn mount_gpt(&mut self) -> Result<(), Error> {
        let disk = self.cache.end;
        let head = self.boot_sector(1)?;
        let (table, count, size) = (u64_at(&head, 72), u32_at(&head, 80), u32_at(&head, 84));
        if head[..8] != *b"EFI PART" || size != 128 || table < 2 || table >= disk as u64 {
            return Err(Error::NoFilesystem);
        }
        for i in 0..count.min(128) {
            let sector = table as u32 + i / 4;
            if sector >= disk {
                break;
            }
            let p = &self.cache.sector(sector, Fill::Line)?[i as usize % 4 * 128..][..128];
            let at = u64_at(p, 32);
            if p[..16].iter().any(|&b| b != 0) && at > 0 && at < disk as u64 {
                let b = self.boot_sector(at as u32)?;
                if self.try_volume(at as u32, &b)? {
                    return Ok(());
                }
            }
        }
        Err(Error::NoFilesystem)
    }

    /// False if there is none at this sector.
    fn try_volume(&mut self, at: u32, b: &[u8; SECTOR]) -> Result<bool, Error> {
        if !signed(b) {
            return Ok(false);
        }
        (self.free, self.hint, self.full, self.info, self.info_changed) = (u32::MAX, 2, false, 0, false);
        if b[3..11] == *b"EXFAT   " {
            return self.try_exfat(at, b);
        }
        let room = self.cache.end - at;
        let (sectors, reserved, fats, slots) = (b[13] as u32, u16_at(b, 14) as u32, b[16] as u32, u16_at(b, 17) as u32);
        let total = match u16_at(b, 19) {
            0 => u32_at(b, 32),
            n => n as u32,
        };
        let fat32 = u16_at(b, 22) == 0;
        let length = if fat32 { u32_at(b, 36) } else { u16_at(b, 22) as u32 };
        if !matches!(b[0], 0xeb | 0xe9 | 0xe8) || u16_at(b, 11) as usize != SECTOR || !sectors.is_power_of_two() || reserved == 0 || !matches!(fats, 1 | 2)
            || length == 0 || slots % 16 != 0 || fat32 != (slots == 0)
        {
            return Ok(false);
        }
        let before = reserved as u64 + fats as u64 * length as u64 + slots as u64 / 16;
        if before + sectors as u64 > total as u64 || before + sectors as u64 > room as u64 {
            return Ok(false);
        }
        let before = before as u32;
        let clusters = (total - before) / sectors;
        self.format = if fat32 {
            Format::Fat32
        } else if clusters < 4085 {
            Format::Fat12
        } else {
            Format::Fat16
        };
        // no cluster that has no place in the FAT, or that is not on the disk
        let entries = length as u64 * SECTOR as u64 * 8 / match self.format {
            Format::Fat12 => 12,
            Format::Fat16 => 16,
            _ => 32,
        };
        let numbers = if fat32 { 0x0fff_fff5 } else { 0xfff5 };
        self.clusters = clusters.min(entries.saturating_sub(2) as u32).min(numbers).min((room - before) / sectors);
        (self.sectors, self.table, self.data) = (sectors, at + reserved, at + before);
        (self.root, self.root_slots) = if fat32 { (u32_at(b, 44) & 0x0fff_ffff, 0) } else { (at + reserved + fats * length, slots) };
        if fat32 && !self.valid(self.root) {
            self.format = Format::None;
            return Ok(false);
        }
        let mirrored = fats == 2 && !(fat32 && b[40] & 0x80 != 0);
        if fat32 && !mirrored && fats == 2 && b[40] & 15 == 1 {
            self.table += length;
        }
        if fat32 && let info = u16_at(b, 48) as u32 && info > 0 && info < reserved {
            let s = self.cache.sector(at + info, Fill::One)?;
            if signed(s) && u32_at(s, 0) == 0x4161_5252 && u32_at(s, 484) == 0x6141_7272 {
                let (free, hint) = (u32_at(s, 488), u32_at(s, 492));
                self.info = at + info;
                self.free = if free <= self.clusters { free } else { u32::MAX };
                self.hint = hint;
            }
        }
        self.cache.reset();
        (self.cache.start, self.cache.end) = (at, at + total.min(room));
        self.cache.mirrored = if mirrored { (self.table, length) } else { (0, 0) };
        Ok(true)
    }

    fn try_exfat(&mut self, at: u32, b: &[u8; SECTOR]) -> Result<bool, Error> {
        let room = self.cache.end - at;
        let (total, table, length, heap, clusters, root) =
            (u64_at(b, 72).min(room as u64) as u32, u32_at(b, 80), u32_at(b, 84), u32_at(b, 88), u32_at(b, 92), u32_at(b, 96));
        let (sector_shift, cluster_shift, fats) = (b[108], b[109], b[110]);
        if b[11..64].iter().any(|&b| b != 0) || sector_shift != 9 || cluster_shift > 16 || !matches!(fats, 1 | 2) || table < 24 || heap >= total
            || table as u64 + length as u64 * fats as u64 > heap as u64
        {
            return Ok(false);
        }
        self.sectors = 1 << cluster_shift;
        self.clusters = clusters.min((total - heap) / self.sectors).min((length as u64 * 128).saturating_sub(2) as u32).min(0xffff_fff5);
        let second = fats == 2 && b[106] & 1 != 0;
        (self.table, self.data, self.root) = (at + table + if second { length } else { 0 }, at + heap, root);
        (self.root_slots, self.capitals) = (0, (0, 0));
        if !self.valid(root) {
            return Ok(false);
        }
        self.cache.reset();
        (self.cache.start, self.cache.end) = (at, at + total);
        self.format = Format::ExFat;
        let found = self.find_tables(second);
        if !matches!(found, Ok(true)) {
            self.format = Format::None;
            self.cache.reset();
        }
        match found {
            Err(Error::Damaged) => Ok(false),
            r => r,
        }
    }
    /// The bitmap of the used clusters and the upper case, from the root directory.
    fn find_tables(&mut self, second: bool) -> Result<bool, Error> {
        let mut bitmap = false;
        let (mut w, mut cluster, mut left) = (self.sector_of(self.root)?, self.root, 4096u32);
        'all: loop {
            for i in 0..self.sectors {
                let mut s = [0; SECTOR];
                s.copy_from_slice(self.cache.sector(w + i, Fill::Line)?);
                for e in s.chunks_exact(32) {
                    let (first, bytes) = (u32_at(e, 20), u64_at(e, 24));
                    match e[0] {
                        0 => break 'all,
                        0x81 if (e[1] & 1 != 0) == second => {
                            if bytes < self.clusters.div_ceil(8) as u64 || !self.in_a_row(first, bytes)? {
                                return Ok(false);
                            }
                            self.bitmap = self.sector_of(first)?;
                            bitmap = true;
                        }
                        0x82 if (2..=0x20000).contains(&bytes) && self.in_a_row(first, bytes)? => self.capitals = (self.sector_of(first)?, bytes as u32),
                        _ => {}
                    }
                }
                left -= 1;
                if left == 0 {
                    break 'all;
                }
            }
            match self.next(cluster)? {
                Some(c) => (cluster, w) = (c, self.sector_of(c)?),
                None => break,
            }
        }
        Ok(bitmap)
    }
    fn in_a_row(&mut self, first: u32, bytes: u64) -> Result<bool, Error> {
        if bytes > self.clusters as u64 * self.cluster_bytes() as u64 {
            return Ok(false);
        }
        for i in 0..self.clusters_of(bytes).saturating_sub(1) {
            if self.next(first + i)? != Some(first + i + 1) {
                return Ok(false);
            }
        }
        Ok(self.valid(first))
    }
}
