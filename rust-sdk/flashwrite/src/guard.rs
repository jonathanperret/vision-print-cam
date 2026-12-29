//! What the installer and the restorer may change in the flash, and the rule that `spi::change`, the only code that writes, asks before
//! anything is sent to the chip. Nothing of the camera here, so that it is tested on the computer (../run_emu_checks.sh).
use core::ops::Range;

const SECTOR: u32 = 4096;
/// The settings and the album, which belong to whoever uses the camera: never compared, never written.
pub const SETTINGS: usize = 0x1f_8000;

pub const PROGRAM: Range<u32> = 0x0e_3000..SETTINGS as u32;
pub const STARTER: Range<u32> = 0x00_3000..0x01_e000;
/// The starter's second place is so much further.
pub const SPARE: u32 = STARTER.end - STARTER.start;
/// The sector with the first instructions and the chooser: written over a flash that does not start our starter yet. After that it is what starts
/// the camera, and it is never written again.
pub const ENTRY: Range<u32> = 0x01_2000..0x01_3000;
/// The first instruction of what the stock bootstrap enters: `l.j` to the starter.
pub const JUMP_AT: u32 = 0x2618;
pub const JUMP: [u8; 4] = [0x00, 0x40, 0x00, 0x00];
/// How many sectors the BootROM loads, in the header.
pub const COUNT_AT: u32 = 0x28;
pub const COUNT: [u8; 4] = 226u32.to_le_bytes();

/// Everything the installer can change in a flash that does not start our starter yet,
pub const FIRST_TIME: Allowed = Allowed { sectors: &[PROGRAM, STARTER, STARTER.end..STARTER.end + SPARE], words: &[(JUMP_AT, JUMP), (COUNT_AT, COUNT)] };
/// and in one that does: the sector that starts the camera is left alone.
pub const UPDATE: Allowed =
    Allowed { sectors: &[PROGRAM, STARTER.start..ENTRY.start, ENTRY.end..STARTER.end, STARTER.end..STARTER.end + SPARE], words: &[(COUNT_AT, COUNT)] };
/// Everything the restorer can change.
pub const RESTORER: Allowed = Allowed { sectors: &[0..SETTINGS as u32], words: &[] };

/// What a program may change.
pub struct Allowed {
    /// Whole sectors that may be erased and programmed.
    pub sectors: &'static [Range<u32>],
    /// Places outside them that may be programmed, without an erase, with exactly these bytes.
    pub words: &'static [(u32, [u8; 4])],
}

pub enum Change<'a> {
    /// At most to the end of the 256-byte page.
    Program(u32, &'a [u8]),
    /// The 4 KB sector that begins here.
    Erase(u32),
}

impl Allowed {
    fn sector(&self, address: u32) -> bool {
        self.sectors.iter().any(|r| r.contains(&address))
    }
    pub fn permits(&self, what: &Change) -> bool {
        match *what {
            Change::Program(address, data) => {
                let in_page = !data.is_empty() && data.len() <= 256 - (address as usize & 255);
                let in_sector = in_page && self.sector(address) && self.sector(address + data.len() as u32 - 1);
                let word = self.words.iter().any(|(at, bytes)| *at == address && bytes[..] == *data);
                in_sector || in_page && word
            }
            Change::Erase(address) => address % SECTOR == 0 && self.sector(address),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Beyond the chip's 2 MB, whose addresses would come round to its start.
    const PAST_THE_END: u32 = 0x40_0000;

    /// Every sector and page, and odd places: only those in `may` (written here a second time, not taken from the code) can be changed.
    fn only(allowed: &Allowed, may: &[Range<u32>]) {
        let inside = |at: u32| may.iter().any(|r| r.contains(&at));
        for at in (0..PAST_THE_END).step_by(SECTOR as usize) {
            assert_eq!(allowed.permits(&Change::Erase(at)), inside(at), "erase {at:06x}");
            for odd in [1, 4, 256, 4095] {
                assert!(!allowed.permits(&Change::Erase(at + odd)), "erase {:06x}", at + odd);
            }
        }
        for at in (0..PAST_THE_END).step_by(256) {
            assert_eq!(allowed.permits(&Change::Program(at, &[0; 256])), inside(at), "program {at:06x}");
            for (at, len) in [(at, 1), (at + 24, 4), (at + 255, 1)] {
                assert_eq!(allowed.permits(&Change::Program(at, &[0xa5; 256][..len])), inside(at), "program {at:06x}, {len} bytes");
            }
            // the chip would go on at the start of the page
            for (at, len) in [(at + 1, 256), (at + 254, 4)] {
                assert!(!allowed.permits(&Change::Program(at, &[0xa5; 256][..len])), "program {at:06x}, {len} bytes, over the page's end");
            }
            assert!(!allowed.permits(&Change::Program(at, &[])), "program {at:06x}, nothing");
        }
        for at in [u32::MAX, u32::MAX - 3, u32::MAX - 4095] {
            assert!(!allowed.permits(&Change::Erase(at)) && !allowed.permits(&Change::Program(at, &[0])), "{at:08x}");
        }
    }

    #[test]
    fn the_first_time() {
        only(&FIRST_TIME, &[0x00_3000..0x03_9000, 0x0e_3000..0x1f_8000]);
    }

    /// The sector 0x12000 starts the camera: no part of it may change.
    #[test]
    fn an_update() {
        only(&UPDATE, &[0x00_3000..0x01_2000, 0x01_3000..0x03_9000, 0x0e_3000..0x1f_8000]);
    }

    /// The places changed without an erase: with these bytes, all four and nothing more.
    #[test]
    fn words() {
        let (jump, count) = ((0x2618, [0x00, 0x40, 0x00, 0x00]), (0x28, [0xe2, 0, 0, 0]));
        for (allowed, words) in [(&FIRST_TIME, &[jump, count][..]), (&UPDATE, &[count])] {
            for &(at, bytes) in words {
                let erasable = allowed.permits(&Change::Erase(at & !(SECTOR - 1)));
                assert!(!erasable, "{at:06x}");
                assert!(allowed.permits(&Change::Program(at, &bytes)));
                assert!(!allowed.permits(&Change::Program(at, &bytes[..3])));
                assert!(!allowed.permits(&Change::Program(at, &[bytes[0], bytes[1], bytes[2], bytes[3], 0xff])));
                assert!(!allowed.permits(&Change::Program(at + 4, &bytes)) && !allowed.permits(&Change::Program(at - 4, &bytes)));
                for bit in 0..32 {
                    let other = (u32::from_le_bytes(bytes) ^ 1 << bit).to_le_bytes();
                    assert!(!allowed.permits(&Change::Program(at, &other)), "{at:06x}: {other:02x?}");
                }
            }
        }
        // the jump is made once
        assert!(!UPDATE.permits(&Change::Program(jump.0, &jump.1)));
    }

    #[test]
    fn restorer() {
        only(&RESTORER, &[0..0x1f_8000]);
    }
}
