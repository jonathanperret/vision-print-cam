//! The commands that talk to the camera over USB: the program tools/usb, built when one is asked for. It is apart because vpc runs around every
//! rustc, and should not need libusb for that.
use crate::{Result, paths};
use std::process::Command;

pub const USAGE: &str = "\
The camera, over USB (each says its options with --help; nothing here writes the flash):
  broker                          holds the camera's USB for the other commands, with sudo; leave it running
  launch FILE.elf --who \"SESSION\" --what \"WHAT FOR\" [--dry-run]
                                  loads a program into the camera's RAM and starts it
  apxd info | logs | ...          talks to a running program
  camdump                         reads the BootROM and the flash into files
  claim ...                       who is using the camera
";

/// None if it is not one of ours.
pub fn run(command: &str, args: &[String]) -> Option<Result<i32>> {
    ["broker", "launch", "apxd", "camdump", "claim"].contains(&command).then(|| {
        let folder = paths::root().join("tools/usb");
        // Built as the user, also when the command then runs as root. The command itself starts in the caller's folder.
        let manifest = folder.join("Cargo.toml");
        paths::succeed(paths::cargo(&paths::root()).args(["build", "--release", "--quiet", "--manifest-path"]).arg(manifest))?;
        let program = folder.join("target/release/vpc-usb");
        let mut ours = if command == "broker" { Command::new("sudo") } else { Command::new(&program) };
        if command == "broker" {
            ours.arg(&program);
        }
        paths::status(ours.arg(command).args(args))
    })
}
