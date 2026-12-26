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
/// The sector with the first instructions and the chooser: written over layout 1 only, where nothing uses it. After that it is what starts the camera.
pub const ENTRY: Range<u32> = 0x01_2000..0x01_3000;
pub const CHOOSER_AT: u32 = 0x01_26e4;
/// The instruction that becomes the jump to the chooser, and the steps to it: up to the last, each does nothing at power-on (tools/flash_image.py).
pub const TURN_AT: u32 = 0x01_26bc;
pub const TURN: [u32; 4] = [0xa480_000a, 0x8480_000a, 0x8400_000a, 0x0400_000a];
/// The first instruction of what the stock bootstrap enters: `l.j` to the starter.
pub const JUMP_AT: u32 = 0x2618;
pub const JUMP: [u8; 4] = [0x00, 0x40, 0x00, 0x00];
/// How many sectors the BootROM loads, in the header.
pub const COUNT_AT: u32 = 0x28;
pub const COUNT: [u8; 4] = 226u32.to_le_bytes();

/// Everything the installer can change over layout 1,
pub const OVER_ONE: Allowed = Allowed { sectors: &[PROGRAM, STARTER, STARTER.end..STARTER.end + SPARE], words: &[(JUMP_AT, JUMP), (COUNT_AT, COUNT)], blank: &[] };
/// and over the others: the sector that starts the camera is never erased.
pub const OVER_TWO: Allowed = Allowed {
    sectors: &[PROGRAM, STARTER.start..ENTRY.start, ENTRY.end..STARTER.end, STARTER.end..STARTER.end + SPARE],
    words: &[
        (COUNT_AT, COUNT),
        (TURN_AT, TURN[0].to_le_bytes()),
        (TURN_AT, TURN[1].to_le_bytes()),
        (TURN_AT, TURN[2].to_le_bytes()),
        (TURN_AT, TURN[3].to_le_bytes()),
    ],
    blank: &[CHOOSER_AT..ENTRY.end],
};
/// Everything the restorer can change.
pub const RESTORER: Allowed = Allowed { sectors: &[0..SETTINGS as u32], words: &[], blank: &[] };

/// What a program may change.
pub struct Allowed {
    /// Whole sectors that may be erased and programmed.
    pub sectors: &'static [Range<u32>],
    /// Places outside them that may be programmed, without an erase, with exactly these bytes.
    pub words: &'static [(u32, [u8; 4])],
    /// Places outside them that may be programmed but not erased.
    pub blank: &'static [Range<u32>],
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
                let blank = in_page && self.blank.iter().any(|r| r.contains(&address) && address + data.len() as u32 <= r.end);
                in_sector || in_page && word || blank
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
    /// `blank`: may be programmed, not erased.
    fn only(allowed: &Allowed, may: &[Range<u32>], blank: Range<u32>) {
        let programmed = |at: u32, len: u32| may.iter().any(|r| r.contains(&at)) || blank.contains(&at) && at + len <= blank.end;
        let inside = |at: u32| may.iter().any(|r| r.contains(&at));
        for at in (0..PAST_THE_END).step_by(SECTOR as usize) {
            assert_eq!(allowed.permits(&Change::Erase(at)), inside(at), "erase {at:06x}");
            for odd in [1, 4, 256, 4095] {
                assert!(!allowed.permits(&Change::Erase(at + odd)), "erase {:06x}", at + odd);
            }
        }
        for at in (0..PAST_THE_END).step_by(256) {
            assert_eq!(allowed.permits(&Change::Program(at, &[0; 256])), programmed(at, 256), "program {at:06x}");
            for (at, len) in [(at, 1), (at + 24, 4), (at + 255, 1)] {
                assert_eq!(allowed.permits(&Change::Program(at, &[0xa5; 256][..len])), programmed(at, len as u32), "program {at:06x}, {len} bytes");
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
    fn over_layout_one() {
        only(&OVER_ONE, &[0x00_3000..0x03_9000, 0x0e_3000..0x1f_8000], 0..0);
    }

    /// The sector 0x12000 starts the camera: only its blank end may be filled.
    #[test]
    fn over_the_others() {
        only(&OVER_TWO, &[0x00_3000..0x01_2000, 0x01_3000..0x03_9000, 0x0e_3000..0x1f_8000], 0x01_26e4..0x01_3000);
        for (at, len, may) in [(0x01_26e4, 28, true), (0x01_26e3, 1, false), (0x01_26e0, 8, false), (0x01_2700, 256, true), (0x01_2fff, 1, true), (0x01_2f00, 256, true)] {
            assert_eq!(OVER_TWO.permits(&Change::Program(at, &[0xa5; 256][..len])), may, "{at:06x}, {len} bytes");
        }
    }

    /// The places changed without an erase: with these bytes, all four and nothing more.
    #[test]
    fn words() {
        let count = (0x28, [0xe2, 0, 0, 0]);
        let turn = [[0x0a, 0, 0x80, 0xa4], [0x0a, 0, 0x80, 0x84], [0x0a, 0, 0, 0x84], [0x0a, 0, 0, 0x04]].map(|bytes| (0x01_26bc, bytes));
        for (allowed, words) in [(&OVER_ONE, &[(0x2618, [0x00, 0x40, 0x00, 0x00]), count][..]), (&OVER_TWO, &[count, turn[0], turn[1], turn[2], turn[3]])] {
            for &(at, bytes) in words {
                let erasable = allowed.permits(&Change::Erase(at & !(SECTOR - 1)));
                assert!(!erasable, "{at:06x}");
                assert!(allowed.permits(&Change::Program(at, &bytes)));
                assert!(!allowed.permits(&Change::Program(at, &bytes[..3])));
                assert!(!allowed.permits(&Change::Program(at, &[bytes[0], bytes[1], bytes[2], bytes[3], 0xff])));
                assert!(!allowed.permits(&Change::Program(at + 4, &bytes)) && !allowed.permits(&Change::Program(at - 4, &bytes)));
                for bit in 0..32 {
                    let other = (u32::from_le_bytes(bytes) ^ 1 << bit).to_le_bytes();
                    assert_eq!(allowed.permits(&Change::Program(at, &other)), words.contains(&(at, other)), "{at:06x}: {other:02x?}");
                }
            }
        }
        // over layout 1 the turn is not made by itself (its sector is written whole), and the jump is not touched over the others
        assert!(!OVER_TWO.permits(&Change::Program(0x2618, &[0x00, 0x40, 0x00, 0x00])));
    }

    #[test]
    fn restorer() {
        only(&RESTORER, &[0..0x1f_8000], 0..0);
    }
}
