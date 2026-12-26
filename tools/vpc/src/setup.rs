//! `vpc setup`: the compiler, from the project's own release on GitHub into rust-sdk/toolchain/.
use crate::{Result, paths, sha256};
use std::path::Path;
use std::process::Command;

const RELEASE: &str = "https://github.com/jonathanperret/vision-print-cam/releases/download/toolchain-20261226-f0541b1";
/// The systems a release of .github/workflows/rust-toolchain.yml has an archive for, as it names them.
const SYSTEM: Option<&str> = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    Some("macos-arm64")
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some("linux-x64")
} else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
    Some("linux-arm64")
} else {
    None
};
const SOURCES: &str = "to build it from its sources: README.md, \"On Linux\"";
/// What the compiler's programs need from Homebrew.
const LIBRARIES: [&str; 5] = ["gmp", "mpfr", "libmpc", "isl", "zstd"];

fn io<T>(what: &Path, r: std::io::Result<T>) -> Result<T> {
    r.map_err(|e| format!("{}: {e}", what.display()))
}

pub fn setup(force: bool) -> Result {
    let mac = cfg!(target_os = "macos");
    let place = paths::toolchain();
    if paths::backend().exists() && !force {
        println!("{} is there already (--force: again)", place.display());
    } else if let Some(system) = SYSTEM {
        fetch(&place, &format!("rust-jt5295-{system}.tar.gz"))?;
    } else {
        return Err(format!("the compiler is only published for macOS on Apple Silicon and for Linux on x86-64 and arm64; {SOURCES}"));
    }
    let missing: Vec<_> = LIBRARIES.into_iter().filter(|l| mac && !Path::new("/opt/homebrew/opt").join(l).exists()).collect();
    if !missing.is_empty() {
        println!("still needed: brew install {}", missing.join(" "));
    }
    // rustup installs what rust-sdk/rust-toolchain.toml names.
    paths::succeed(paths::cargo(&paths::sdk()).env_remove("RUSTUP_TOOLCHAIN").arg("--version"))?;
    paths::succeed(paths::binutil("ld")?.arg("--version").stdout(std::process::Stdio::null()))
}

fn fetch(place: &Path, rust: &str) -> Result {
    let work = place.join("download");
    io(&work, std::fs::create_dir_all(&work))?;
    let get = |name: &str| {
        let to = work.join(name);
        paths::succeed(Command::new("curl").args(["-fL", "--retry", "3", "-o"]).arg(&to).arg(format!("{RELEASE}/{name}")))
    };
    get("SHA256SUMS")?;
    let sums = String::from_utf8_lossy(&paths::read(&work.join("SHA256SUMS"))?).into_owned();
    let checked = |name: &str| {
        let wanted = sums.lines().filter_map(|l| l.split_once(char::is_whitespace)).find(|(_, n)| n.trim_start_matches([' ', '*']) == name).map(|(sum, _)| sum);
        if wanted.is_none() {
            return Err(format!("the release {} has no {name}; {SOURCES}", RELEASE.rsplit('/').next().unwrap_or(RELEASE)));
        }
        let good = || paths::read(&work.join(name)).is_ok_and(|data| wanted == Some(&sha256::hex(&data)));
        if !good() {
            get(name)?;
        }
        if good() { Ok(()) } else { Err(format!("{name} is not what SHA256SUMS says")) }
    };
    let unpack = |name: &str| {
        let to = work.join(name.trim_end_matches(".tar.gz"));
        let _ = std::fs::remove_dir_all(&to);
        io(&to, std::fs::create_dir_all(&to))?;
        paths::succeed(Command::new("tar").arg("-xzf").arg(work.join(name)).arg("-C").arg(&to)).map(|_| to)
    };
    let put = |from: &Path, to: &Path| {
        let _ = std::fs::remove_dir_all(to);
        io(from, std::fs::rename(from, to))
    };
    checked(rust)?;
    let rust = unpack(rust)?;
    // the back end last: `setup` takes it as the sign that all is there
    for name in ["gcc-install", "bin", "LICENSES", "SOURCES.txt", "rustc_codegen_gcc"] {
        put(&rust.join(name), &place.join(name))?;
    }
    io(&work, std::fs::remove_dir_all(&work))
}
