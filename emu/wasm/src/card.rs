//! The memory card a program finds on the page: a volume made in memory with the files the page gives.
use fat::{Disk, DiskError, Error, Mode, Volume};

const MIB: usize = 1 << 20;
/// Room left for what the programs write. From 65 MiB on `fat` makes a FAT16 volume; below that a FAT12 one, which the kernel does not read (rust-sdk/kernel).
const ROOM: usize = 72 * MIB;

struct Image(Vec<u8>);
impl Disk for Image {
    fn sectors(&self) -> u32 {
        (self.0.len() / 512) as u32
    }
    fn read(&mut self, sector: u32, to: &mut [u8]) -> Result<(), DiskError> {
        let at = sector as usize * 512;
        to.copy_from_slice(self.0.get(at..at + to.len()).ok_or(DiskError::Failed)?);
        Ok(())
    }
    fn write(&mut self, sector: u32, from: &[u8]) -> Result<(), DiskError> {
        let at = sector as usize * 512;
        self.0.get_mut(at..at + from.len()).ok_or(DiskError::Failed)?.copy_from_slice(from);
        Ok(())
    }
    fn sync(&mut self) -> Result<(), DiskError> {
        Ok(())
    }
}

/// The whole card, with `files` (path, contents) on it. The folders of their paths are made.
pub fn make(files: &[(String, Vec<u8>)]) -> Result<Vec<u8>, Error> {
    let size = files.iter().map(|(_, data)| data.len().next_multiple_of(MIB)).sum::<usize>() + ROOM;
    let mut volume: Volume<Image> = Volume::new(Image(vec![0; size]));
    volume.format()?;
    volume.mount()?;
    for (path, data) in files {
        let path = format!("/{}", path.trim_start_matches('/'));
        for (end, _) in path.match_indices('/').skip(1) {
            match volume.create_dir(&path[..end]) {
                Ok(()) | Err(Error::Exists) => {}
                Err(e) => return Err(e),
            }
        }
        let file = volume.open(&path, Mode::CreateNew)?;
        volume.write(file, data)?;
        volume.close(file)?;
    }
    volume.unmount()?;
    Ok(std::mem::take(&mut volume.disk().0))
}
