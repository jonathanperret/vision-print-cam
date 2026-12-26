//! `vpc setup`: the compiler, from the project's own release on GitHub into rust-sdk/toolchain/.
use crate::{Result, paths, sha256};
use std::path::Path;
use std::process::Command;

const RELEASE: &str = "https://github.com/jonathanperret/vision-print-cam/releases/download/toolchain-20261226-ae42a93";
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
/// The C toolchain, of which only binutils is used, in the releases for macOS alone. Newer releases have them in the first file.
const C: &str = "or1k-appotech-elf-macos-arm64.tar.gz";
const TOOLS: [&str; 10] = ["as", "ld", "objdump", "objcopy", "nm", "size", "readelf", "addr2line", "ar", "strip"];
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
    let both = |name: &str| {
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
    let unpack = |name: &str, what: &[String]| {
        let to = work.join(name.trim_end_matches(".tar.gz"));
        let _ = std::fs::remove_dir_all(&to);
        io(&to, std::fs::create_dir_all(&to))?;
        paths::succeed(Command::new("tar").arg("-xzf").arg(work.join(name)).arg("-C").arg(&to).args(what)).map(|_| to)
    };
    let put = |from: &Path, to: &Path| {
        let _ = std::fs::remove_dir_all(to);
        io(from, std::fs::rename(from, to))
    };
    both(rust)?;
    let rust = unpack(rust, &[])?;
    let gcc = place.join("gcc-install");
    put(&rust.join("gcc-install"), &gcc)?;
    // A release of the present workflow holds everything, laid out as here.
    let whole = rust.join("bin").exists();
    if whole {
        for name in ["bin", "LICENSES", "SOURCES.txt"] {
            put(&rust.join(name), &place.join(name))?;
        }
    } else {
        both(C)?;
        let mut wanted: Vec<_> = TOOLS.iter().map(|t| format!("install/bin/or1k-appotech-elf-{t}")).collect();
        // hard links to the files here
        wanted.extend(["install/or1k-appotech-elf/bin".into(), "install/LICENSES/binutils-gdb".into(), "install/SOURCES.txt".into()]);
        let c = unpack(C, &wanted)?;
        put(&c.join("install/bin"), &place.join("bin"))?;
        put(&c.join("install/LICENSES/binutils-gdb"), &place.join("bin/LICENSES"))?;
        put(&c.join("install/SOURCES.txt"), &place.join("bin/SOURCES.txt"))?;
        // libgccjit's GCC driver looks for them here; else it would run the Mac's own.
        let theirs = gcc.join("or1k-appotech-elf/bin");
        io(&theirs, std::fs::create_dir_all(&theirs))?;
        for tool in ["as", "ld"] {
            let link = theirs.join(tool);
            let _ = std::fs::remove_file(&link);
            io(&link, std::os::unix::fs::symlink(format!("../../../bin/or1k-appotech-elf-{tool}"), &link))?;
        }
    }
    // last: `setup` takes it as the sign that all is there
    put(&rust.join(if whole { "rustc_codegen_gcc" } else { "pkg/rustc_codegen_gcc" }), &place.join("rustc_codegen_gcc"))?;
    io(&work, std::fs::remove_dir_all(&work))
}
