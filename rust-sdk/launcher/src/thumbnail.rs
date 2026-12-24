//! The picture in a program's file (../../../tools/program_file.py), for the list and the page before the start. The camera application
//! uses it too.
use alloc::{boxed::Box, vec, vec::Vec};

pub const WIDTH: usize = 96;
pub const HEIGHT: usize = 72;
const BYTES: usize = WIDTH * HEIGHT * 3 / 2;
/// The part of a file it is in.
const FRONT: usize = 22 * 512;
/// Of the picture in the list, half as wide and as high.
pub const SMALL_WIDTH: usize = WIDTH / 2;

/// The file's picture as the screen takes it, or `None`: it has none, or not one of ours, or the card did not give it.
/// `from` puts the file's beginning, as much as fits, where it is told and says how much that was.
pub fn read(from: impl FnOnce(&mut [u8]) -> Option<usize>) -> Option<Box<[u8]>> {
    let mut front = vec![0; FRONT];
    let length = from(&mut front)?.min(FRONT);
    let at = find(&front[..length])?;
    front.copy_within(at..at + BYTES, 0);
    front.truncate(BYTES);
    Some(front.into_boxed_slice())
}

/// Where the section named `.thumbnail` is. Nothing in the file is trusted: the list shows files that were not checked yet.
fn find(file: &[u8]) -> Option<usize> {
    let half = |at: usize| Some(u16::from_le_bytes(file.get(at..at.checked_add(2)?)?.try_into().ok()?) as usize);
    let word = |at: usize| Some(u32::from_le_bytes(file.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize);
    if !file.starts_with(b"\x7fELF\x01\x01") || half(46)? != 40 {
        return None;
    }
    let (table, count, names) = (word(32)?, half(48)?.min(16), half(50)?);
    // As far as the table can be in `file`, which keeps the sums below small.
    if table == 0 || table > FRONT || names >= count {
        return None;
    }
    let names = word(table + 40 * names + 16)?;
    (0..count).map(|n| table + 40 * n).find_map(|section| {
        let (name, kind, at, size) = (word(section)?, word(section + 4)?, word(section + 16)?, word(section + 20)?);
        let named = file.get(names.checked_add(name)?..)?.starts_with(b".thumbnail\0");
        (named && kind == 1 && size == BYTES && at <= file.len() && file.len() - at >= BYTES).then_some(at)
    })
}

/// At half size: the mean of each four pixels.
pub fn small(picture: &[u8]) -> Box<[u8]> {
    let mut out = Vec::with_capacity(BYTES / 4);
    let (luma, chroma) = picture.split_at(WIDTH * HEIGHT);
    for rows in luma.chunks_exact(2 * WIDTH) {
        out.extend((0..WIDTH).step_by(2).map(|x| ((rows[x] as u32 + rows[x + 1] as u32 + rows[WIDTH + x] as u32 + rows[WIDTH + x + 1] as u32 + 2) / 4) as u8));
    }
    for rows in chroma.chunks_exact(2 * WIDTH) {
        // V and U by turns
        out.extend((0..WIDTH / 2).map(|n| {
            let x = n / 2 * 4 + n % 2;
            ((rows[x] as u32 + rows[x + 2] as u32 + rows[WIDTH + x] as u32 + rows[WIDTH + x + 2] as u32 + 2) / 4) as u8
        }));
    }
    out.into_boxed_slice()
}
