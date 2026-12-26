//! Where things are, and starting other programs.
use crate::Result;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The program's target, as Cargo names it: the file's name.
pub const TARGET: &str = "or1k-appotech-none";

/// The repository this tool was built in.
pub fn root() -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    here.ancestors().nth(2).unwrap_or(here).to_path_buf()
}
pub fn sdk() -> PathBuf {
    root().join("rust-sdk")
}
/// Cargo's output for the camera (`target-dir` in rust-sdk/.cargo/config.toml).
pub fn linked(name: &str) -> PathBuf {
    sdk().join("target").join(TARGET).join("debug").join(name)
}

pub fn toolchain() -> PathBuf {
    std::env::var_os("VPC_TOOLCHAIN").map(PathBuf::from).unwrap_or_else(|| sdk().join("toolchain"))
}
pub const DYLIB: &str = if cfg!(target_os = "macos") { "dylib" } else { "so" };
/// A program already built, for the tests.
#[cfg(test)]
pub fn image(name: &str) -> PathBuf {
    root().join("images").join(format!("{name}.elf"))
}
pub fn backend() -> PathBuf {
    toolchain().join("rustc_codegen_gcc/target/release").join(format!("librustc_codegen_gcc.{DYLIB}"))
}
pub fn libgccjit() -> PathBuf {
    toolchain().join("gcc-install/lib").join(format!("libgccjit.{DYLIB}"))
}
/// The folder of the assembler and the linker. A toolchain put in place before `vpc setup` existed has only links to them.
pub fn binutils() -> PathBuf {
    let bin = toolchain().join("bin");
    if bin.join("or1k-appotech-elf-ld").exists() {
        return bin;
    }
    let ld = toolchain().join("gcc-install/or1k-appotech-elf/bin/ld");
    ld.canonicalize().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or(bin)
}
pub fn binutil(name: &str) -> Result<Command> {
    let path = binutils().join(format!("or1k-appotech-elf-{name}"));
    if !path.exists() {
        return Err(format!("no {}: `cargo vpc setup` downloads the compiler", path.display()));
    }
    Ok(Command::new(path))
}

/// Cargo in a folder, with nothing left of the Cargo or the rustup that may have started us.
pub fn cargo(folder: &Path) -> Command {
    let mut command = Command::new("cargo");
    command.current_dir(folder);
    for (name, _) in std::env::vars_os() {
        let name = name.to_string_lossy();
        if (name.starts_with("CARGO") && name != "CARGO_HOME") || name.starts_with("RUSTC") || matches!(&*name, "RUSTUP_TOOLCHAIN" | "RUSTFLAGS" | "TARGET" | "HOST" | "OUT_DIR" | "MAKEFLAGS") {
            command.env_remove(&*name);
        }
    }
    command
}

pub fn status(command: &mut Command) -> Result<i32> {
    let name = command.get_program().to_string_lossy().into_owned();
    Ok(command.status().map_err(|e| format!("{name}: {e}"))?.code().unwrap_or(1))
}
pub fn succeed(command: &mut Command) -> Result {
    let what = [command.get_program()].into_iter().chain(command.get_args()).map(|a| a.to_string_lossy()).take(4).collect::<Vec<_>>().join(" ");
    match status(command)? {
        0 => Ok(()),
        code => Err(format!("`{what} ...` failed ({code})")),
    }
}

pub fn read(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}
pub fn write(path: &Path, data: &[u8]) -> Result {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    std::fs::write(path, data).map_err(|e| format!("{}: {e}", path.display()))
}
/// As it is shown to people: from the current folder if it is under it, else from the repository.
pub fn shown(path: &Path) -> String {
    let here = std::env::current_dir().unwrap_or_default();
    path.strip_prefix(&here).or_else(|_| path.strip_prefix(root())).unwrap_or(path).display().to_string()
}
