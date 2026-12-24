//! The kernel's code for FAT and programs on the computer, over a card's image. Built and used by ../tools/check_fat.py.
//!   host IMAGE list FOLDER         one line per entry: long or short name, short name, size, cluster, `d` for a folder
//!   host IMAGE read FOLDER NAME    the file's contents
//!   host IMAGE load FOLDER NAME    checks a program, then loads it and gives the 4 MB of RAM; what no piece covers is 0x5a
//!   host IMAGE menu FOLDER NAME KERNEL    the same for the launcher's file, with the file KERNEL running where the kernel is
#[path = "src/api.rs"]
mod api;
#[path = "src/app.rs"]
mod app;
#[path = "src/elf.rs"]
mod elf;
#[path = "src/fat.rs"]
mod fat;
#[path = "src/record.rs"]
mod record;
use api::{Entry, Error};
use fat::{Block, Disk, File, Folder, Volume};
use std::io::Write;

/// The card, the sector just read, the one that would continue it, and the number of times the reading had to begin elsewhere.
struct Image(Vec<u8>, Block, u32, u32);
impl Disk for Image {
    fn sectors(&self) -> u32 {
        (self.0.len() / 512) as u32
    }
    fn read(&mut self, sector: u32, go_on: bool) -> Result<&Block, Error> {
        assert!(sector < self.sectors(), "sector outside the card");
        assert!(self.2 == 0 || sector == self.2, "the sector asked for ahead was not the one wanted");
        self.3 += (self.2 == 0) as u32;
        self.2 = if go_on { sector + 1 } else { 0 };
        let bytes = &self.0[sector as usize * 512..][..512];
        self.1 = core::array::from_fn(|n| u32::from_le_bytes(bytes[4 * n..4 * n + 4].try_into().unwrap()));
        Ok(&self.1)
    }
}

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).expect("a name that is not UTF-8")
}

fn go(arguments: &[String]) -> Result<Vec<u8>, Error> {
    let (mut disk, mut volume, mut folder) = (Image(std::fs::read(&arguments[0]).unwrap(), [0; 128], 0, 0), Volume::EMPTY, Folder::EMPTY);
    let mut e = Entry::EMPTY;
    volume.mount(&mut disk)?;
    let root = volume.root();
    let mut at = root;
    if arguments[2] != "/" {
        folder.find(&mut volume, &mut disk, root, arguments[2].as_bytes(), &mut e)?;
        at = e.cluster;
    }
    let mut out = Vec::new();
    if arguments[1] == "list" {
        folder.open(at);
        while folder.next(&mut volume, &mut disk, &mut e)? {
            let (name, short) = (text(&e.name[..e.name_len as usize]), String::from_utf8_lossy(&e.short[..e.short_len as usize]));
            out.extend(format!("{name}\t{short}\t{}\t{}\t{}\n", e.size, e.cluster, if e.folder { "d" } else { "" }).bytes());
        }
        assert!(!folder.next(&mut volume, &mut disk, &mut e)?);
        return Ok(out);
    }
    folder.find(&mut volume, &mut disk, at, arguments[3].as_bytes(), &mut e)?;
    if arguments[1] == "read" {
        let mut file = File::open(e.cluster, e.size);
        while file.left != 0 {
            out.extend(file.next(&mut volume, &mut disk)?.iter().flat_map(|w| w.to_le_bytes()));
        }
        out.truncate(e.size as usize);
        return Ok(out);
    }
    // On the camera the RAM is where the program will be; here it is `out`.
    out.resize(4 << 20, 0x5a);
    let launcher = arguments[1] == "menu";
    if launcher {
        let kernel = std::fs::read(&arguments[4]).unwrap();
        out[0x3f_9000..][..kernel.len()].copy_from_slice(&kernel);
    }
    let ram = (out.as_mut_ptr() as usize).wrapping_sub(0x0200_0000);
    let mut program = app::Program::EMPTY;
    program.open(&mut volume, &mut disk, e.cluster, e.size, 0x023f_9000, launcher)?;
    while !program.read(&mut volume, &mut disk, 7, ram, false)? {}
    program.clear(ram, || {});
    program.rewind(e.cluster, e.size);
    disk.3 = 0;
    while !program.read(&mut volume, &mut disk, 64, ram, true)? {}
    eprintln!("entry {:#x}, {} readings", program.header.entry, disk.3);
    Ok(out)
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match go(&arguments) {
        Ok(out) => std::io::stdout().write_all(&out).unwrap(),
        Err(e) => {
            println!("{e:?}");
            std::process::exit(3)
        }
    }
}
