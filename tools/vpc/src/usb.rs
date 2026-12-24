//! The commands that talk to the camera over USB.
//!
//! They belong to the library crate tools/usb. Until it is here they are the Python scripts of the same names, started as they are.
use crate::paths;

pub const USAGE: &str = "\
The camera, over USB:
  ramlaunch, apxd, camusb, camdump, camclaim   as tools/NAME.py
";

/// None if it is not one of ours.
pub fn run(command: &str, args: &[String]) -> Option<i32> {
    if !["ramlaunch", "apxd", "camusb", "camdump", "camclaim"].contains(&command) {
        return None;
    }
    let root = paths::root();
    let mut python = std::process::Command::new(root.join(".venv/bin/python"));
    python.arg(root.join("tools").join(format!("{command}.py"))).args(args);
    Some(paths::status(&mut python).unwrap_or_else(|why| {
        eprintln!("vpc: {why}");
        1
    }))
}
