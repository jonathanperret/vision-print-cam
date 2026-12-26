//! What Cargo calls while it builds a program: around rustc, then as the linker.
use crate::{Result, check, elf::Linked, paths, program, sha256};
use std::path::{Path, PathBuf};

/// The linker script of all the programs but the launcher.
fn script() -> PathBuf {
    paths::sdk().join("apx/apx.ld")
}

/// Two files a program's folder may have, for its speed: the functions it runs from on-chip RAM (`apx::load_internal_code!`), and the order of
/// the others. `rust-sdk/order.sh` makes both.
const INSIDE: &str = "code-inside.ld";
const ORDER: &str = "code-order.ld";

/// e_machine of an ELF file.
const OPENRISC: [u8; 2] = [92, 0];

fn option<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().position(|a| a == name).and_then(|n| args.get(n + 1)).map(String::as_str)
}

/// Runs rustc (rustc-wrapper in rust-sdk/.cargo/config.toml), for the camera with the GCC back end: its place is not something the configuration
/// file can say from its own folder.
pub fn rustc(rustc: &str, args: &[String]) -> Result<i32> {
    let mut command = std::process::Command::new(rustc);
    let ours = option(args, "--target").or_else(|| args.iter().find_map(|a| a.strip_prefix("--target="))).is_some_and(|t| t.contains(paths::TARGET));
    if !ours {
        return paths::status(command.args(args));
    }
    let (backend, libgccjit) = (paths::backend(), paths::libgccjit());
    if !backend.exists() || !libgccjit.exists() {
        return Err(format!("no compiler in {}: `cargo vpc setup` downloads it", paths::toolchain().display()));
    }
    command.arg(format!("-Zcodegen-backend={}", backend.display())).env("CG_GCCJIT_LIBRARY_PATH", libgccjit);
    // libgccjit calls the GCC driver it came with by name.
    let mut path = vec![paths::toolchain().join("gcc-install/bin"), paths::binutils()];
    path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()));
    command.env("PATH", std::env::join_paths(path).map_err(|e| e.to_string())?);
    // The same program from the same sources in any folder on any computer.
    let home = |variable: &str, folder: &str| {
        std::env::var_os(variable).map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(folder)))
    };
    let mut prefixes = vec![(format!("{}/", paths::root().display()), "/")];
    if let Some(cargo) = home("CARGO_HOME", ".cargo") {
        prefixes.push((cargo.join("registry/src").display().to_string(), ""));
    }
    if let (Some(rustup), Some(toolchain)) = (home("RUSTUP_HOME", ".rustup"), std::env::var_os("RUSTUP_TOOLCHAIN")) {
        prefixes.push((format!("{}/", rustup.join("toolchains").join(toolchain).join("lib/rustlib/src/rust").display()), "/"));
    }
    let same = metadata(args, &prefixes);
    command.args(args.iter().map(|a| if a.starts_with("metadata=") { &same } else { a }));
    command.args(prefixes.iter().map(|(from, to)| format!("--remap-path-prefix={from}={to}")));
    let code = paths::status(&mut command)?;
    if code == 0 {
        match option(args, "--crate-type") {
            Some("bin") => depend(args),
            Some(_) => mark(args)?,
            None => {}
        }
    }
    Ok(code)
}

/// What tells a crate from the others in its symbols' names, in the place of Cargo's. Cargo's depends on the computer as soon as a crate it needs has
/// a build script (compiler_builtins has one), and GCC's choices of registers and the order of the constants depend on the names. One program
/// has a crate from the same sources with the same features once only.
fn metadata(args: &[String], prefixes: &[(String, &str)]) -> String {
    let mut text = option(args, "--crate-name").unwrap_or("").to_string();
    for source in args.iter().filter(|a| a.ends_with(".rs")) {
        let short = prefixes.iter().find_map(|(from, to)| source.strip_prefix(from.as_str()).map(|rest| format!("{to}{rest}")));
        text += &format!(" {}", short.as_ref().unwrap_or(source));
    }
    let mut features: Vec<_> = args.windows(2).filter(|w| w[0] == "--cfg").map(|w| w[1].as_str()).collect();
    features.sort();
    for feature in features {
        text += &format!(" {feature}");
    }
    format!("metadata={}", &sha256::hex(text.as_bytes())[..16])
}

/// Where rustc writes a crate, without the ending.
fn output(args: &[String], prefix: &str) -> Option<PathBuf> {
    let extra = args.iter().find_map(|a| a.strip_prefix("extra-filename=")).unwrap_or("");
    Some(Path::new(option(args, "--out-dir")?).join(format!("{prefix}{}{extra}", option(args, "--crate-name")?)))
}
fn with_ending(path: PathBuf, ending: &str) -> PathBuf {
    let mut path = path.into_os_string();
    path.push(ending);
    path.into()
}

/// rustc puts files of its own in a library, as objects for the architecture the target file has to name in the place of OpenRISC (SPARC). The
/// first of them makes ld take the whole library for one of an unknown machine: they are given OpenRISC's number.
fn mark(args: &[String]) -> Result {
    let Some(path) = output(args, "lib").map(|p| with_ending(p, ".rlib")).filter(|p| p.exists()) else { return Ok(()) };
    let mut library = paths::read(&path)?;
    let mut at = 8;
    while let Some(size) = library.get(at + 48..at + 58).and_then(|s| std::str::from_utf8(s).ok()?.trim().parse::<usize>().ok()) {
        let object = at + 60;
        if library[object..].starts_with(b"\x7fELF") {
            library[object + 18..object + 20].copy_from_slice(&OPENRISC);
        }
        at = object + size.next_multiple_of(2);
    }
    paths::write(&path, &library)
}

/// Adds what the link reads to the files rustc says a program is made from, so that Cargo builds it again when one of them changes.
fn depend(args: &[String]) {
    let Some(path) = output(args, "").map(|p| with_ending(p, ".d")) else { return };
    let Ok(text) = std::fs::read_to_string(&path) else { return };
    let mut more = vec![script()];
    more.extend(std::env::current_exe());
    let folder = std::env::var_os("CARGO_MANIFEST_DIR").map(PathBuf::from);
    more.extend(folder.iter().flat_map(|f| ["thumbnail.png", INSIDE, ORDER].map(|n| f.join(n))).filter(|p| p.exists()));
    let more: String = more.iter().map(|p| format!(" {}", p.display().to_string().replace(' ', "\\ "))).collect();
    // Cargo reads the first line that has files.
    let mut done = false;
    let lines: Vec<String> = text.lines().map(|l| if !done && !l.starts_with('#') && l.contains(": ") { done = true; format!("{l}{more}") } else { l.into() }).collect();
    let _ = std::fs::write(&path, lines.join("\n") + "\n");
}

/// The linker's part. `args` are rustc's for GNU ld.
pub fn link(args: &[String]) -> Result {
    let out = PathBuf::from(option(args, "-o").ok_or("link: no -o")?);
    let folder = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").ok_or("link: this is for Cargo to call")?);
    let name = std::env::var("CARGO_BIN_NAME").map_err(|_| "link: not a [[bin]]")?;
    let mut ld = paths::binutil("ld")?;
    ld.args(["-EL", "--no-warn-rwx-segments", "--build-id=none"]);
    std::fs::create_dir_all(folder.join("build")).map_err(|e| e.to_string())?;
    ld.arg(format!("-Map={}", folder.join("build").join(format!("{name}.map")).display()));
    // before the main script: it adds a section to it
    if folder.join(INSIDE).exists() {
        ld.arg(format!("-T{}", folder.join(INSIDE).display()));
    }
    let ordered = folder.join(ORDER).exists();
    if ordered {
        ld.arg(format!("--section-ordering-file={}", folder.join(ORDER).display()));
    }
    if !args.iter().any(|a| a.starts_with("-T")) {
        ld.arg(format!("-T{}", script().display()));
    }
    // One object is rustc's own too, a list of names to keep. The entry point brings in all that is needed.
    let foreign = |arg: &str| arg.ends_with(".o") && std::fs::read(arg).is_ok_and(|o| o.starts_with(b"\x7fELF") && o.get(18..20) != Some(&OPENRISC));
    // (the launcher's list of its kernel's functions is a linker script too)
    let (scripts, others): (Vec<_>, Vec<_>) = args.iter().filter(|a| !foreign(a)).partition(|a| a.ends_with(".ld"));
    ld.args(scripts).arg("--start-group").args(others).arg("--end-group");
    paths::succeed(&mut ld)?;
    if ordered {
        multiply_in_place(&out)?;
    }
    finish(&out, &folder, &name)
}

/// Puts the CPU's multiply and divide in the place of the calls to them. The compiler calls `__mulsi3`, `__divsi3` and `__udivsi3`, which are one
/// instruction and a return (jt5295's `intrinsics.rs`). `l.jal __mulsi3` is as long as that instruction, and nothing after a call counts on the
/// link register: the one can stand where the other was. Saves about 8 cycles of 24 each time, and the cache a line.
fn multiply_in_place(path: &Path) -> Result {
    let linked = Linked::read(paths::read(path)?)?;
    let mut file = linked.file.clone();
    let code: Vec<_> = linked.sections.iter().filter(|s| s.alloc && s.code && !s.empty).collect();
    let word = |at: usize| u32::from_le_bytes([linked.file[at], linked.file[at + 1], linked.file[at + 2], linked.file[at + 3]]);
    let mut routines = Vec::new();
    for name in ["__mulsi3", "__divsi3", "__udivsi3"] {
        let Some(symbol) = linked.symbol(name) else { continue };
        let section = code.iter().find(|s| (s.address..s.end()).contains(&symbol.address)).ok_or_else(|| format!("{name} is not in the code"))?;
        let at = section.offset + (symbol.address - section.address) as usize;
        // opcode 0x38, to r11 from r3 and r4; then l.jr r9
        if word(at) & 0xffff_f800 != 0xe163_2000 || word(at + 4) != 0x4400_4800 {
            return Err(format!("{name} is not one instruction and a return"));
        }
        routines.push((symbol.address, word(at)));
    }
    for s in code {
        for n in (0..s.size as usize / 4 * 4).step_by(4) {
            let call = word(s.offset + n);
            // l.jal, its distance in words in 26 bits with a sign
            let to = (s.address + n as u32).wrapping_add(((call << 6) as i32 >> 4) as u32);
            if call >> 26 == 1
                && let Some((_, instruction)) = routines.iter().find(|r| r.0 == to)
            {
                file[s.offset + n..][..4].copy_from_slice(&instruction.to_le_bytes());
            }
        }
    }
    paths::write(path, &file)
}

/// Checks what was linked and makes the program of it: FOLDER/build/NAME.elf, and NAME-linked.elf, the same with its symbols.
pub fn finish(linked: &Path, folder: &Path, name: &str) -> Result {
    let wrong = |why: String| format!("{name} is not good: {why}");
    let file = Linked::read(paths::read(linked)?).map_err(wrong)?;
    check::linked(&file, true).map_err(wrong)?;
    let mut program = program::Program::from_linked(&file, &[]);
    program.sign();
    let picture = folder.join("thumbnail.png");
    program.picture = picture.exists().then(|| program::nv21(&picture)).transpose()?;
    let build = folder.join("build");
    paths::write(&build.join(format!("{name}.elf")), &program.file().map_err(wrong)?)?;
    let with_symbols = build.join(format!("{name}-linked.elf"));
    std::fs::copy(linked, &with_symbols).map(|_| ()).map_err(|e| format!("{}: {e}", with_symbols.display()))
}
