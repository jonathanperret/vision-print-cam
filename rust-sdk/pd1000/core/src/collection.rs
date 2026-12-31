//! The species met, kept in a file: ported from `include/journal.h` of Julien Dorra's
//! printer-cam-lib, which keeps them in the camera's flash. Its rules are kept: a list only grows,
//! there are two copies each with its checksum, one is written and read back before the other is
//! touched, and what cannot be understood is left alone. Its sixteen records a sector, which spare
//! the flash erasing, have no use in a file: there is one record a copy, in a sector of its own.
use crate::species::NAMES;

pub const PATH: &str = "/APPS/pd1000.sav";
const FOLDER: &str = "/APPS";
/// A new file is made under this name first: one that has the other is whole.
const NEW: &str = "/APPS/pd1000.new";

pub const SPECIES: usize = NAMES.len();
const BYTES: usize = SPECIES.div_ceil(8);
const SECTOR: usize = 512;
/// The length of the file.
pub const LENGTH: usize = 2 * SECTOR;

const _: () = assert!(SPECIES == 237);

type Set = [u8; BYTES];

/// The file, where a card's driver takes whole sectors without a copy.
#[repr(C, align(32))]
#[derive(Clone, Copy, PartialEq, Eq)]
struct File([u8; LENGTH]);

/// What a card that cannot be read or written gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Failed;

/// The card. All that a function wrote is there to stay when it returns.
pub trait Files {
    /// Fills `to` from the start of a file and gives the file's length; `None` if there is none.
    fn read(&mut self, path: &str, to: &mut [u8]) -> Result<Option<u64>, Failed>;
    /// Makes a file, or empties it, and writes it.
    fn create(&mut self, path: &str, from: &[u8]) -> Result<(), Failed>;
    /// Writes over a part of a file that exists.
    fn write(&mut self, path: &str, at: u64, from: &[u8]) -> Result<(), Failed>;
    fn rename(&mut self, from: &str, to: &str) -> Result<(), Failed>;
    /// Makes a folder if it is not there.
    fn folder(&mut self, path: &str) -> Result<(), Failed>;
}

/// What is known of the species just caught.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Discovery {
    /// It could not be kept.
    Unsaved,
    /// Never met before; and how many now are.
    New(u32),
    /// The same, for one that was.
    Known(u32),
}

impl Discovery {
    /// `status_line`: what the analysis and the receipt say.
    pub fn text(&self, fr: bool) -> &'static str {
        match (self, fr) {
            (Discovery::Unsaved, true) => "NON SAUV@E",
            (Discovery::Unsaved, false) => "UNSAVED",
            (Discovery::New(_), true) => "NOUVELLE",
            (Discovery::New(_), false) => "NEW",
            (Discovery::Known(_), true) => "CONNUE",
            (Discovery::Known(_), false) => "KNOWN",
        }
    }
    pub(crate) fn is_new(&self) -> bool {
        matches!(self, Discovery::New(_))
    }
    pub(crate) fn count(&self) -> Option<u32> {
        match self {
            Discovery::Unsaved => None,
            Discovery::New(n) | Discovery::Known(n) => Some(*n),
        }
    }
}

/// CRC-32, as in ZIP files.
fn crc(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |crc, &b| {
        (0..8).fold(crc ^ b as u32, |v, _| (v >> 1) ^ (0xedb8_8320 & (v & 1).wrapping_neg()))
    })
}

/// One copy (`did_encode`): what it is, the list, the checksum of both, and at the end what it is
/// again.
fn encode(copy: usize, set: &Set) -> [u8; SECTOR] {
    let mut s = [255; SECTOR];
    s[..4].copy_from_slice(b"PDID");
    s[4..8].copy_from_slice(&[1, copy as u8, 0, SPECIES as u8]);
    s[8..8 + BYTES].copy_from_slice(set);
    let sum = crc(&s[..8 + BYTES]);
    s[8 + BYTES..12 + BYTES].copy_from_slice(&sum.to_le_bytes());
    s.copy_within(..8, SECTOR - 8);
    s
}
/// The list of a copy, if every byte of it is right.
fn decode(copy: usize, sector: &[u8]) -> Option<Set> {
    let set: Set = sector[8..8 + BYTES].try_into().ok()?;
    let spare = set[BYTES - 1] >> (SPECIES - 8 * (BYTES - 1));
    (sector == encode(copy, &set) && spare == 0).then_some(set)
}
/// Whether `a` has all that `b` has.
fn contains(a: &Set, b: &Set) -> bool {
    a.iter().zip(b).all(|(a, b)| a & b == *b)
}

fn read(files: &mut impl Files) -> Result<Option<File>, Failed> {
    let mut file = File([0; LENGTH]);
    match files.read(PATH, &mut file.0)? {
        None => Ok(None),
        Some(length) if length == LENGTH as u64 => Ok(Some(file)),
        Some(_) => Err(Failed), // not ours
    }
}

/// Adds a species to the collection (`did_save`), at each successful analysis.
pub fn save(files: &mut impl Files, species: i32) -> Discovery {
    add(files, species).unwrap_or(Discovery::Unsaved)
}
fn add(files: &mut impl Files, species: i32) -> Result<Discovery, Failed> {
    let n = usize::try_from(species - 1).ok().filter(|&n| n < SPECIES).ok_or(Failed)?;
    let (byte, bit) = (n / 8, 1 << (n % 8));
    let Some(mut file) = read(files)? else {
        let mut set = [0; BYTES];
        set[byte] = bit;
        let mut file = File([0; LENGTH]);
        for (copy, sector) in file.0.chunks_exact_mut(SECTOR).enumerate() {
            sector.copy_from_slice(&encode(copy, &set));
        }
        files.folder(FOLDER)?;
        files.create(NEW, &file.0)?;
        files.rename(NEW, PATH)?;
        return if read(files)? == Some(file) { Ok(Discovery::New(1)) } else { Err(Failed) };
    };
    let copies = [0, 1].map(|c| decode(c, &file.0[c * SECTOR..(c + 1) * SECTOR]));
    if copies == [None, None] {
        return Err(Failed); // not ours, or lost: it is not written over
    }
    // a damaged copy has nothing, and is the one written first
    let lists = copies.map(|c| c.unwrap_or([0; BYTES]));
    let latest = !contains(&lists[0], &lists[1]) as usize;
    if !contains(&lists[latest], &lists[1 - latest]) {
        return Err(Failed); // two histories
    }
    let mut set = lists[latest];
    let known = set[byte] & bit != 0;
    set[byte] |= bit;
    for (nth, copy) in [1 - latest, latest].into_iter().enumerate() {
        if copies[copy] == Some(set) {
            continue;
        }
        let place = copy * SECTOR..(copy + 1) * SECTOR;
        file.0[place.clone()].copy_from_slice(&encode(copy, &set));
        let written = files.write(PATH, place.start as u64, &file.0[place]);
        if written.is_err() || read(files) != Ok(Some(file)) {
            // one good copy keeps the find; the other is put right at the next analysis
            if !known && nth == 0 {
                return Err(Failed);
            }
            break;
        }
    }
    let count = set.iter().map(|b| b.count_ones()).sum();
    Ok(if known { Discovery::Known(count) } else { Discovery::New(count) })
}
