//! What the camera keeps for itself in its flash, **reading only**: the settings and the keys' calibration, as the two texts that a card
//! holds in `/CAMERA.CFG` and `/KEYS.CFG`. The camera application writes them (camera-app/src/saved.rs); every program may read them.
//!
//! Two sectors that the stock firmware left blank, in eight places of 1 KB, used in turn: the newest record that is whole counts, so one that was cut
//! short by a power-off leaves the one before.
use crate::flash::Flash;
use core::ops::Range;

pub const PLACE: Range<u32> = 0x1f_a000..0x1f_c000;
pub const SECTOR: u32 = 0x1000;
pub const SIZE: usize = 1024;
pub const PLACES: u32 = (PLACE.end - PLACE.start) / SIZE as u32;
pub const MARK: [u8; 4] = *b"VPCK";
/// The mark, the number of the record, its check, the lengths of the two texts.
const HEAD: usize = 16;
/// The settings' line for the volume, 0 to [`VOLUME_MAX`].
pub const VOLUME_MAX: u8 = 7;

#[repr(C, align(32))]
pub struct Record {
    bytes: [u8; SIZE],
    /// Its place, 0 to [`PLACES`].
    pub place: u32,
}
fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}
/// Of everything but the mark and the check itself (FNV-1a).
fn check(bytes: &[u8; SIZE]) -> u32 {
    bytes[4..8].iter().chain(&bytes[12..]).fold(0x811c_9dc5, |sum, &b| (sum ^ b as u32).wrapping_mul(0x0100_0193))
}
impl Record {
    /// None: the texts are too long together.
    pub fn new(number: u32, settings: &str, keys: &str) -> Option<Record> {
        let mut bytes = [0xff; SIZE];
        let (middle, end) = (HEAD + settings.len(), HEAD + settings.len() + keys.len());
        bytes.get_mut(HEAD..middle)?.copy_from_slice(settings.as_bytes());
        bytes.get_mut(middle..end)?.copy_from_slice(keys.as_bytes());
        bytes[..4].copy_from_slice(&MARK);
        bytes[4..8].copy_from_slice(&number.to_le_bytes());
        bytes[12..14].copy_from_slice(&(settings.len() as u16).to_le_bytes());
        bytes[14..16].copy_from_slice(&(keys.len() as u16).to_le_bytes());
        let sum = check(&bytes);
        bytes[8..12].copy_from_slice(&sum.to_le_bytes());
        Some(Record { bytes, place: 0 })
    }
    fn texts(&self) -> Option<(&str, &str)> {
        let lengths = word(&self.bytes, 12);
        let middle = HEAD + (lengths & 0xffff) as usize;
        let text = |r: Range<usize>| core::str::from_utf8(self.bytes.get(r)?).ok();
        Some((text(HEAD..middle)?, text(middle..middle + (lengths >> 16) as usize)?))
    }
    fn whole(&self) -> bool {
        self.bytes[..4] == MARK && word(&self.bytes, 8) == check(&self.bytes) && self.texts().is_some()
    }
    pub fn bytes(&self) -> &[u8; SIZE] {
        &self.bytes
    }
    pub fn number(&self) -> u32 {
        word(&self.bytes, 4)
    }
    /// As `/CAMERA.CFG`; empty if there are none.
    pub fn settings(&self) -> &str {
        self.texts().map_or("", |t| t.0)
    }
    /// As `/KEYS.CFG`; empty if the camera has not been calibrated.
    pub fn keys(&self) -> &str {
        self.texts().map_or("", |t| t.1)
    }
    /// In percent, as the speaker takes it.
    pub fn volume(&self) -> Option<u32> {
        volume(self.settings())
    }
    /// The newest one in the flash. 2 ms.
    pub fn find(flash: &mut Flash) -> Option<Record> {
        let mut numbers = [None; PLACES as usize];
        for (n, place) in numbers.iter_mut().zip(0..) {
            let mut head = [0; 8];
            flash.read(PLACE.start + place * SIZE as u32, &mut head).ok()?;
            *n = (head[..4] == MARK).then(|| word(&head, 4));
        }
        let mut record = Record { bytes: [0; SIZE], place: 0 };
        while let Some((place, _)) = numbers.iter().enumerate().filter(|n| n.1.is_some()).max_by_key(|n| *n.1) {
            record.place = place as u32;
            flash.read(PLACE.start + record.place * SIZE as u32, &mut record.bytes).ok()?;
            if record.whole() {
                return Some(record);
            }
            numbers[place] = None;
        }
        None
    }
    /// The same for a program that does not have the flash open.
    pub fn read() -> Option<Record> {
        let mut flash = Flash::open().ok()?;
        flash.fast(true);
        Record::find(&mut flash)
    }
}
/// The volume in a settings' text, in percent.
pub fn volume(settings: &str) -> Option<u32> {
    let value = settings.lines().filter_map(|l| l.trim().strip_prefix("volume=")).last()?;
    value.parse::<u8>().ok().filter(|&n| n <= VOLUME_MAX).map(|n| n as u32 * 100 / VOLUME_MAX as u32)
}
