//! `vpc`: builds the camera's programs, checks them, runs them. What it does and why: README.md.
//!
//! It is also what Cargo calls to build a program (rust-sdk/.cargo/config.toml): around rustc, as the linker, and to run the result.
mod build;
mod check;
mod elf;
mod kernel;
mod link;
mod paths;
mod program;
mod setup;
mod sha256;
mod tables;
mod usb;

use std::path::Path;

pub type Result<T = ()> = std::result::Result<T, String>;

const USAGE: &str = "\
usage: vpc COMMAND        (PROGRAM: its name, `demo`, or its folder; none: all of them)
  setup [--force]                 downloads the compiler into rust-sdk/toolchain
  build [PROGRAM...]              builds FOLDER/build/NAME.elf
  publish [--new] PROGRAM...      copies what was built to images/, whose programs are in Git; --new: one that is not there yet
  fill                            copies images/ to the build/ folders where nothing is built, for the check suites
  run PROGRAM [--camera] [...]    builds it and starts it in the emulator, with the emulator's options that follow; --camera: on the camera
  size [PROGRAM...]               what a built program takes, and the memory it leaves; --symbols: its biggest parts too
  test [FOLDER...]                the tests that run on this computer
  disasm PROGRAM                  its machine code
  symbol PROGRAM NAME             the address of a variable or function whose name ends in NAME
  symbols PROGRAM                 every name and its address
A program's file:
  show FILE.elf                   what is in it
  check FILE.elf...               whether it is whole; a file of the linker's (-linked.elf): the checks made when it was linked
  thumbnail FILE.elf PICTURE.png  puts a picture in, 96 x 72, and changes nothing else
  pack LINKED.elf FILE.elf [--build-id ID] [--thumbnail PICTURE.png] [--free SECTION]... [--data ADDRESS:FILE]...
  deflate FILE OUT                a raw deflate stream, as small as zopfli makes it (about 4 % under zlib): for the flash, which holds little
  tables [--write]                compares (or writes) apx's sensor tables with the camera's flash dump
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(match run(&args) {
        Ok(code) => code,
        Err(why) => {
            eprintln!("vpc: {why}");
            1
        }
    })
}

fn deflate(from: &Path, to: &Path) -> Result {
    let data = std::fs::read(from).map_err(|e| format!("{}: {e}", from.display()))?;
    // twice the usual number of blocks: 700 bytes less on the camera application; more passes than the usual 15, 50 less
    let options = zopfli::Options { maximum_block_splits: 30, ..Default::default() };
    let mut out = Vec::new();
    zopfli::compress(options, zopfli::Format::Deflate, &data[..], &mut out).map_err(|e| e.to_string())?;
    std::fs::write(to, out).map_err(|e| format!("{}: {e}", to.display()))
}

fn run(args: &[String]) -> Result<i32> {
    let Some((command, rest)) = args.split_first() else {
        print!("{USAGE}{}", usb::USAGE);
        return Ok(2);
    };
    let file = |n: usize| rest.get(n).map(Path::new).ok_or_else(|| format!("{command}: a file is missing (vpc alone shows how it is used)"));
    match command.as_str() {
        "setup" => setup::setup(rest.iter().any(|a| a == "--force"))?,
        "build" => build::build(rest)?,
        "publish" => build::publish(rest)?,
        "fill" => build::fill()?,
        "run" => return build::run(rest),
        "size" => build::size(rest)?,
        "test" => build::test(rest)?,
        "disasm" => return build::disasm(rest),
        "symbol" => build::symbol(rest)?,
        "symbols" => return build::symbols(rest),
        "show" => program::show(file(0)?)?,
        "check" => check::files(rest)?,
        "thumbnail" => program::put_thumbnail(file(0)?, file(1)?)?,
        "pack" => program::pack_command(rest)?,
        "deflate" => deflate(file(0)?, file(1)?)?,
        "tables" => tables::tables(rest.iter().any(|a| a == "--write"))?,
        // What Cargo and the launcher's build script call.
        "link" => link::link(rest)?,
        "run-linked" => return build::run_linked(rest),
        "kernel" => kernel::build(file(0)?)?,
        rustc if Path::new(rustc).file_stem().is_some_and(|n| n == "rustc") => return link::rustc(rustc, rest),
        _ => {
            return usb::run(command, rest).unwrap_or_else(|| Err(format!("no command {command:?} (vpc alone lists them)")));
        }
    }
    Ok(0)
}
