//! The host's side of the camera's USB: the broker that holds the device as root, the launcher of programs into RAM, the debug link of a
//! running image, the read-only dump, and the claim that keeps two sessions from using the camera at once.
//! Nothing here writes the camera's flash.
pub mod apxd;
pub mod broker;
pub mod bus;
pub mod cam;
pub mod claim;
pub mod dump;
pub mod error;
pub mod launch;
pub mod program;
pub mod reader;
mod repo;
pub mod scsi;
mod signal;
mod time;

use std::path::PathBuf;

/// The exit code, or what to print on standard error before leaving with 1.
pub type Outcome = Result<i32, String>;

/// What the commands use of this computer. The tests give another one, with a made-up camera.
pub struct Host {
    /// The folder of the claim and of the broker's socket.
    pub run: PathBuf,
    pub home: PathBuf,
    pub bus: Box<dyn Fn() -> error::Result<Box<dyn bus::Bus>>>,
    pub unmount: fn(),
}
impl Host {
    fn real() -> Result<Host, String> {
        let session = std::cell::OnceCell::<bus::LibUsb>::new();
        let bus = move || -> error::Result<Box<dyn bus::Bus>> {
            if session.get().is_none() {
                let _ = session.set(bus::LibUsb::new()?);
            }
            Ok(Box::new(session.get().unwrap().clone()))
        };
        Ok(Host {
            run: repo::run_folder()?,
            home: home().ok_or("no home folder")?,
            bus: Box::new(bus),
            unmount: launch::unmount_disk,
        })
    }
}
/// The home of the user, of the one who ran sudo if so.
fn home() -> Option<PathBuf> {
    if let Ok(name) = std::env::var("SUDO_USER") {
        use std::os::unix::ffi::OsStringExt;
        let name = std::ffi::CString::new(name).ok()?;
        // SAFETY: a valid C string; the entry returned stays until the next call, and is copied at once.
        unsafe {
            let entry = libc::getpwnam(name.as_ptr());
            if !entry.is_null() {
                let home = std::ffi::CStr::from_ptr((*entry).pw_dir).to_bytes().to_vec();
                return Some(std::ffi::OsString::from_vec(home).into());
            }
        }
    }
    std::env::var_os("HOME").map(PathBuf::from)
}

pub const USAGE: &str = "\
broker                    hold the camera's USB for the other commands; as root, leave it running
launch FILE.elf ...       load a program into the camera's RAM and start it
apxd info | logs | ...    talk to a running program of ours
camdump                   read the BootROM and the flash into files; read only
claim ...                 who is using the camera";

/// Runs one of the commands and returns its exit code; None if `command` is not one of them.
pub fn run(command: &str, args: &[String]) -> Option<i32> {
    let work: fn(&Host, &[String]) -> Outcome = match command {
        "broker" => broker::main,
        "launch" => launch::main,
        "apxd" => apxd::main,
        "camdump" => dump::main,
        "claim" => |host, args| claim::main(&host.run, args),
        _ => return None,
    };
    let outcome = Host::real().and_then(|host| work(&host, args));
    Some(outcome.unwrap_or_else(|why| {
        eprintln!("{why}");
        1
    }))
}
