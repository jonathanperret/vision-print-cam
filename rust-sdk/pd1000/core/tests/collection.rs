//! The collection's file on volumes made in memory: every species, the power going at any sector
//! and in the middle of one, damaged and foreign files, a card that fails.
#[path = "../../../fat/tests/common/mod.rs"]
mod common;

use common::{Image, KINDS, Kind, Ram, make, volume};
use fat::{Disk, DiskError, Entry, Error, Mode, Volume};
use pd1000_core::collection::{Discovery, Failed, Files, LENGTH, PATH, SPECIES, save};

struct Card<D: Disk>(Volume<D, 4, 6>);
impl<D: Disk> Files for Card<D> {
    fn read(&mut self, path: &str, to: &mut [u8]) -> Result<Option<u64>, Failed> {
        let id = match self.0.open(path, Mode::Read) {
            Err(Error::NotFound) => return Ok(None),
            id => id.map_err(|_| Failed)?,
        };
        let read = self.0.read(id, to);
        let length = self.0.len(id);
        let _ = self.0.close(id);
        read.map(|_| Some(length)).map_err(|_| Failed)
    }
    fn create(&mut self, path: &str, from: &[u8]) -> Result<(), Failed> {
        self.put(path, Mode::Replace, 0, from)
    }
    fn write(&mut self, path: &str, at: u64, from: &[u8]) -> Result<(), Failed> {
        self.put(path, Mode::Edit, at, from)
    }
    fn rename(&mut self, from: &str, to: &str) -> Result<(), Failed> {
        self.0.rename(from, to).and_then(|()| self.0.flush()).map_err(|_| Failed)
    }
    fn folder(&mut self, path: &str) -> Result<(), Failed> {
        match self.0.create_dir(path) {
            Ok(()) | Err(Error::Exists) => Ok(()),
            _ => Err(Failed),
        }
    }
}
impl<D: Disk> Card<D> {
    fn put(&mut self, path: &str, mode: Mode, at: u64, from: &[u8]) -> Result<(), Failed> {
        let id = self.0.open(path, mode).map_err(|_| Failed)?;
        let done = self.0.seek(id, at).and_then(|()| self.0.write(id, from));
        self.0.close(id).and(done).map_err(|_| Failed)
    }
}

/// The program at one analysis: mounts, saves, unmounts.
fn catch(disk: &Ram, species: usize) -> Discovery {
    catch_on(volume(disk), species)
}
fn catch_on(mut v: Volume<impl Disk, 4, 6>, species: usize) -> Discovery {
    if v.mount().is_err() {
        return Discovery::Unsaved;
    }
    let mut card = Card(v);
    let found = save(&mut card, species as i32);
    let _ = card.0.unmount();
    found
}
fn file(disk: &Ram) -> Vec<u8> {
    let mut v = volume(disk);
    v.mount().unwrap();
    let mut b = vec![0; LENGTH + 1];
    let n = Card(v).read(PATH, &mut b).unwrap().unwrap();
    b.truncate(n as usize);
    b
}
fn put(disk: &Ram, bytes: &[u8]) {
    let mut v = volume(disk);
    v.mount().unwrap();
    let mut card = Card(v);
    card.create(PATH, bytes).unwrap();
    card.0.unmount().unwrap();
}
fn disk(kind: Kind) -> Ram {
    let clusters = match kind {
        Kind::Fat12 => 2000,
        Kind::Fat16 => 5000,
        Kind::Fat32 => 66000,
        Kind::ExFat => 5000,
    };
    Ram::of(make(kind, 2, clusters, 63))
}
fn copy(disk: &Ram) -> Image {
    disk.0.borrow().copy()
}

#[test]
fn all_of_them() {
    for kind in KINDS {
        let d = disk(kind);
        assert_eq!(catch(&d, 0), Discovery::Unsaved);
        assert_eq!(catch(&d, SPECIES + 1), Discovery::Unsaved);
        for n in 1..=SPECIES {
            assert_eq!(catch(&d, n), Discovery::New(n as u32), "{kind:?}");
            let b = file(&d);
            assert_eq!(b.len(), LENGTH);
            // the same list twice, and a known species writes nothing
            assert_eq!(b[8..38], b[520..550]);
            let writes = d.0.borrow().writes;
            assert_eq!(catch(&d, n / 2 + 1), Discovery::Known(n as u32));
            assert_eq!(d.0.borrow().writes, writes);
        }
    }
}

/// The power goes after any number of sectors: what was met before is still there, and the next
/// analysis goes on.
#[test]
fn power_cut() {
    for kind in KINDS {
        for prior in [0, 1, 16, SPECIES - 1] {
            let before = disk(kind);
            for n in 1..=prior {
                catch(&before, n);
            }
            let mut told = false;
            for cut in 0.. {
                let d = Ram::of(copy(&before));
                d.0.borrow_mut().power = Some(cut);
                let found = catch(&d, prior + 1);
                let whole = !d.0.borrow().gone;
                let after = Ram::of(copy(&d));
                if prior > 0 {
                    let count = match catch(&after, 1) {
                        Discovery::Known(count) => count as usize,
                        other => panic!("{kind:?}, {prior}, {cut}: {other:?}"),
                    };
                    assert!(count == prior || count == prior + 1);
                    // what was said to be kept is
                    assert!(count == prior + 1 || found == Discovery::Unsaved);
                }
                let again = catch(&after, prior + 1);
                let (new, known) =
                    (Discovery::New(prior as u32 + 1), Discovery::Known(prior as u32 + 1));
                assert!(again == known || again == new && found == Discovery::Unsaved);
                assert_eq!(catch(&after, prior + 1), known);
                told |= found == new && !whole;
                if whole {
                    assert_eq!(found, new);
                    break;
                }
            }
            // the first copy alone keeps a find
            assert!(told || prior == 0, "{kind:?}, {prior}");
        }
    }
}

/// Leaves the start of a copy, then zeros, when the power goes in its sector.
struct Torn(Ram);
impl Disk for Torn {
    fn sectors(&self) -> u32 {
        self.0.sectors()
    }
    fn read(&mut self, sector: u32, to: &mut [u8]) -> Result<(), DiskError> {
        self.0.read(sector, to)
    }
    fn write(&mut self, sector: u32, from: &[u8]) -> Result<(), DiskError> {
        let going = self.0.0.borrow().power == Some(0) && !self.0.0.borrow().gone;
        if going && from.starts_with(b"PDID") {
            self.0.0.borrow_mut().set(sector, &[&from[..9], &[0; 503]].concat());
        }
        self.0.write(sector, from)
    }
    fn sync(&mut self) -> Result<(), DiskError> {
        self.0.sync()
    }
}

/// The copy that is behind is the one written first: the power goes twice, the second time in the
/// middle of a sector.
#[test]
fn torn_while_behind() {
    let d = disk(Kind::Fat32);
    (1..=3).for_each(|n| assert_eq!(catch(&d, n), Discovery::New(n as u32)));
    let cut = |from: &Ram, cut, species| {
        let to = Ram::of(copy(from));
        to.0.borrow_mut().power = Some(cut);
        let found = catch_on(Volume::new(Torn(to.clone())), species);
        (found, to.0.borrow().gone, Ram::of(copy(&to)))
    };
    let mut behind = 0;
    for first in 0.. {
        let (found, gone, d) = cut(&d, first, 4);
        if !gone {
            break;
        }
        if found == Discovery::Unsaved {
            continue;
        }
        behind += 1;
        for second in 0.. {
            let (found, gone, d) = cut(&d, second, 5);
            let kept = catch(&d, 4);
            assert!(matches!(kept, Discovery::Known(4 | 5)), "{first} {second}: {kept:?}");
            assert!(kept == Discovery::Known(5) || found == Discovery::Unsaved);
            if !gone {
                assert_eq!(found, Discovery::New(5));
                break;
            }
        }
    }
    assert!(behind > 0);
}

/// A sector half written, at any byte, in either copy.
#[test]
fn torn_copy() {
    let d = disk(Kind::Fat32);
    catch(&d, 5);
    let old = file(&d);
    catch(&d, 200);
    let new = file(&d);
    for copy in 0..2 {
        for at in 0..=512 {
            for rest in [&old, &vec![0; LENGTH], &vec![255; LENGTH]] {
                let mut b = new.clone();
                b[copy * 512 + at..(copy + 1) * 512]
                    .copy_from_slice(&rest[copy * 512 + at..(copy + 1) * 512]);
                put(&d, &b);
                assert_eq!(catch(&d, 5), Discovery::Known(2), "{copy} {at}");
                assert_eq!(file(&d), new);
                // the other way round: the second copy was not written yet
                let mut b = old.clone();
                b[copy * 512..copy * 512 + at].copy_from_slice(&new[copy * 512..copy * 512 + at]);
                put(&d, &b);
                let found = catch(&d, 200);
                assert!(matches!(found, Discovery::New(2) | Discovery::Known(2)), "{copy} {at}");
                assert_eq!(file(&d), new);
            }
        }
    }
}

/// One wrong bit never makes a discovery; what is not understood is not written over.
#[test]
fn damaged_and_foreign() {
    let d = disk(Kind::Fat32);
    catch(&d, 5);
    let good = file(&d);
    for bit in 0..8 * LENGTH {
        let mut b = good.clone();
        b[bit / 8] ^= 1 << (bit % 8);
        put(&d, &b);
        assert_eq!(catch(&d, 5), Discovery::Known(1), "bit {bit}");
        assert_eq!(file(&d), good);
    }
    let other = disk(Kind::Fat32);
    catch(&other, 6);
    let two = [&good[..512], &file(&other)[512..]].concat();
    let swapped = [&good[512..], &good[..512]].concat();
    let long = [&good[..], &[0]].concat();
    let foreign = [&b""[..], b"notes", &good[..1023], &long, &[0; LENGTH], &two, &swapped];
    for b in foreign {
        put(&d, b);
        assert_eq!(catch(&d, 5), Discovery::Unsaved);
        assert_eq!(catch(&d, 7), Discovery::Unsaved);
        assert_eq!(file(&d), b);
    }
}

/// Another case in the names, a file left by an interrupted beginning, a full card, none.
#[test]
fn cards() {
    let d = disk(Kind::Fat32);
    catch(&d, 5);
    let good = file(&d);
    let d = disk(Kind::Fat16);
    let mut v = volume(&d);
    v.mount().unwrap();
    v.create_dir("/Apps").unwrap();
    let mut card = Card(v);
    card.create("/Apps/PD1000.SAV", &good).unwrap();
    card.create("/Apps/PD1000.NEW", b"half").unwrap();
    card.0.unmount().unwrap();
    assert_eq!(catch(&d, 6), Discovery::New(2));
    assert_eq!(catch(&d, 5), Discovery::Known(2));

    let d = disk(Kind::Fat16);
    let mut v = volume(&d);
    v.mount().unwrap();
    v.create_dir("/APPS").unwrap();
    let mut card = Card(v);
    card.create("/APPS/pd1000.new", b"half").unwrap();
    card.0.unmount().unwrap();
    assert_eq!(catch(&d, 6), Discovery::New(1));

    let d = disk(Kind::Fat12);
    let mut v = volume(&d);
    v.mount().unwrap();
    let id = v.open("/full", Mode::Replace).unwrap();
    while v.write(id, &[1; 512]).is_ok() {}
    let _ = v.close(id);
    v.unmount().unwrap();
    assert_eq!(catch(&d, 6), Discovery::Unsaved);
    let mut v = volume(&d);
    v.mount().unwrap();
    assert!(v.stat(PATH, &mut Entry::EMPTY.clone()).is_err());

    d.0.borrow_mut().gone = true;
    assert_eq!(catch(&d, 6), Discovery::Unsaved);
}
