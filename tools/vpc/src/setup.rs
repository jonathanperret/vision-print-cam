//! `vpc setup`: the compiler, from the project's own release on GitHub into rust-sdk/toolchain/.
use crate::{Result, paths, sha256};
use std::path::Path;
use std::process::Command;

/// The release that holds the compiler. .github/workflows/rust-toolchain-macos.yml publishes it under this name, at the commit that names it:
/// to make a new one, change the name here first.
const TAG: &str = "sdk-20261225";
const ARCHIVE: &str = "rust-jt5295-macos-arm64.tar.gz";
/// What the compiler's programs need from Homebrew.
const LIBRARIES: [&str; 5] = ["gmp", "mpfr", "libmpc", "isl", "zstd"];

fn io<T>(what: &Path, r: std::io::Result<T>) -> Result<T> {
    r.map_err(|e| format!("{}: {e}", what.display()))
}

pub fn setup(force: bool) -> Result {
    if !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        return Err("the compiler is only published for macOS on Apple Silicon; tools/build-toolchain.sh builds it from its sources".into());
    }
    let place = paths::toolchain();
    if paths::backend().exists() && !force {
        println!("{} is there already (--force: again)", place.display());
    } else {
        fetch(&place)?;
    }
    let missing: Vec<_> = LIBRARIES.into_iter().filter(|l| !Path::new("/opt/homebrew/opt").join(l).exists()).collect();
    if !missing.is_empty() {
        println!("still needed: brew install {}", missing.join(" "));
    }
    // rustup installs what rust-sdk/rust-toolchain.toml names.
    paths::succeed(paths::cargo(&paths::sdk()).env_remove("RUSTUP_TOOLCHAIN").arg("--version"))?;
    paths::succeed(paths::binutil("ld")?.arg("--version").stdout(std::process::Stdio::null()))
}

fn fetch(place: &Path) -> Result {
    let work = place.join("download");
    io(&work, std::fs::create_dir_all(&work))?;
    let get = |name: &str| {
        let to = work.join(name);
        paths::succeed(Command::new("curl").args(["-fL", "--retry", "3", "-o"]).arg(&to).arg(format!("https://github.com/jonathanperret/vision-print-cam/releases/download/{TAG}/{name}")))
    };
    get("SHA256SUMS")?;
    let sums = String::from_utf8_lossy(&paths::read(&work.join("SHA256SUMS"))?).into_owned();
    let both = |name: &str| {
        let wanted = sums.lines().filter_map(|l| l.split_once(char::is_whitespace)).find(|(_, n)| n.trim_start_matches([' ', '*']) == name).map(|(sum, _)| sum);
        let good = || paths::read(&work.join(name)).is_ok_and(|data| wanted == Some(&sha256::hex(&data)));
        if !good() {
            get(name)?;
        }
        if good() { Ok(()) } else { Err(format!("{name} is not what SHA256SUMS says")) }
    };
    both(ARCHIVE)?;
    let unpacked = work.join("unpacked");
    let _ = std::fs::remove_dir_all(&unpacked);
    io(&unpacked, std::fs::create_dir_all(&unpacked))?;
    paths::succeed(Command::new("tar").arg("-xzf").arg(work.join(ARCHIVE)).arg("-C").arg(&unpacked))?;
    // The archive is laid out as the folder. The back end last: `setup` takes it as the sign that all is there.
    for name in ["gcc-install", "bin", "LICENSES", "SOURCES.txt", "rustc_codegen_gcc"] {
        let to = place.join(name);
        let _ = std::fs::remove_dir_all(&to);
        let _ = std::fs::remove_file(&to);
        io(&to, std::fs::rename(unpacked.join(name), &to))?;
    }
    io(&work, std::fs::remove_dir_all(&work))
}
