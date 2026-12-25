//! Reading what the linker wrote: an ELF file of 32 bits, little endian, with sections and symbols.
use crate::Result;

pub struct Section {
    pub name: String,
    /// It is in memory; it can be written; it is code.
    pub alloc: bool,
    pub write: bool,
    pub code: bool,
    /// Nothing of it in the file.
    pub empty: bool,
    pub address: u32,
    /// Where a program has it when it starts: elsewhere than `address` for code that the program moves itself.
    pub loaded_at: u32,
    pub size: u32,
    /// Its place in the file.
    pub offset: usize,
}
pub struct Symbol {
    pub name: String,
    pub address: u32,
    pub size: u32,
    /// Its section, or none: undefined, or a plain number.
    pub section: Option<usize>,
    pub undefined: bool,
    pub weak: bool,
}
pub struct Linked {
    pub entry: u32,
    pub flags: u32,
    pub sections: Vec<Section>,
    pub symbols: Vec<Symbol>,
    pub file: Vec<u8>,
}

impl Section {
    pub fn end(&self) -> u32 {
        self.address + self.size
    }
}

impl Linked {
    pub fn read(file: Vec<u8>) -> Result<Linked> {
        Self::parse(file).ok_or_else(|| "not a linked ELF file for the camera".into())
    }
    fn parse(file: Vec<u8>) -> Option<Linked> {
        let u16_at = |at: usize| Some(u16::from_le_bytes(file.get(at..at + 2)?.try_into().ok()?) as usize);
        let u32_at = |at: usize| Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?));
        let text = |at: usize| Some(String::from_utf8_lossy(file.get(at..)?.split(|&b| b == 0).next()?).into_owned());
        if file.get(..7)? != b"\x7fELF\x01\x01\x01" || (u16_at(16)?, u16_at(18)?) != (2, 92) {
            return None;
        }
        let (table, count, names) = (u32_at(32)? as usize, u16_at(48)?, u16_at(50)?);
        let field = |section: usize, n: usize| u32_at(table + 40 * section + 4 * n);
        let names_at = field(names, 4)? as usize;
        let (segments, segment_count) = (u32_at(28)? as usize, u16_at(44)?);
        let loaded_at = |address: u32| {
            (0..segment_count).find_map(|n| {
                let field = |k: usize| u32_at(segments + 32 * n + 4 * k);
                let (kind, virt, phys, memory) = (field(0)?, field(2)?, field(3)?, field(5)?);
                (kind == 1 && (virt..virt + memory).contains(&address)).then(|| address - virt + phys)
            })
        };
        let (mut sections, mut symbols) = (Vec::new(), Vec::new());
        for n in 0..count {
            let (kind, flags, offset, size) = (field(n, 1)?, field(n, 2)?, field(n, 4)? as usize, field(n, 5)?);
            sections.push(Section {
                name: text(names_at + field(n, 0)? as usize)?,
                alloc: flags & 2 != 0,
                write: flags & 1 != 0,
                code: flags & 4 != 0,
                empty: kind == 8,
                address: field(n, 3)?,
                loaded_at: loaded_at(field(n, 3)?).unwrap_or(field(n, 3)?),
                size,
                offset,
            });
            if kind != 8 && offset + size as usize > file.len() {
                return None;
            }
            if kind == 2 {
                let strings = field(field(n, 6)? as usize, 4)? as usize;
                for at in (offset + 16..offset + size as usize).step_by(16) {
                    let section = u16_at(at + 14)?;
                    symbols.push(Symbol {
                        name: text(strings + u32_at(at)? as usize)?,
                        address: u32_at(at + 4)?,
                        size: u32_at(at + 8)?,
                        section: (section != 0 && section < count).then_some(section),
                        undefined: section == 0,
                        weak: file[at + 12] >> 4 == 2,
                    });
                }
            }
        }
        Some(Linked { entry: u32_at(24)?, flags: u32_at(36)?, sections, symbols, file })
    }

    pub fn data(&self, section: &Section) -> &[u8] {
        if section.empty { &[] } else { &self.file[section.offset..section.offset + section.size as usize] }
    }
    /// What is in memory, by rising address.
    pub fn loaded(&self) -> Vec<&Section> {
        let mut all: Vec<_> = self.sections.iter().filter(|s| s.alloc && s.size != 0).collect();
        all.sort_by_key(|s| s.address);
        all
    }
    pub fn symbol(&self, name: &str) -> Option<&Symbol> {
        self.symbols.iter().find(|s| s.name == name && !s.undefined)
    }
}
