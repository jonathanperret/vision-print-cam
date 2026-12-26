//! The commands about the programs of rust-sdk/.
use crate::{Result, elf::Linked, link, paths, program::Program, tables};
use std::path::{Path, PathBuf};

/// A program: a [[bin]] of a folder's Cargo.toml.
pub struct Source {
    pub folder: PathBuf,
    pub name: String,
}
impl Source {
    pub fn file(&self) -> PathBuf {
        self.folder.join("build").join(format!("{}.elf", self.name))
    }
    fn linked(&self) -> Result<Linked> {
        let path = self.folder.join("build").join(format!("{}-linked.elf", self.name));
        Linked::read(paths::read(&path).map_err(|why| format!("{why} (vpc build {} makes it)", self.name))?)
    }
}

fn programs(folder: &Path) -> Vec<Source> {
    let text = std::fs::read_to_string(folder.join("Cargo.toml")).unwrap_or_default();
    let (mut found, mut section) = (Vec::new(), "");
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            section = line;
        } else if section == "[[bin]]"
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == "name"
        {
            found.push(Source { folder: folder.to_path_buf(), name: value.trim().trim_matches('"').into() });
        }
    }
    found
}
fn all() -> Vec<Source> {
    let mut folders: Vec<_> = std::fs::read_dir(paths::sdk()).into_iter().flatten().flatten().map(|e| e.path()).collect();
    folders.sort();
    folders.iter().flat_map(|f| programs(f)).collect()
}

/// The programs named: by name, by folder in rust-sdk/, or by path. None named: all of them.
pub fn find(names: &[&str]) -> Result<Vec<Source>> {
    if names.is_empty() {
        return Ok(all());
    }
    let mut found = Vec::new();
    for &name in names {
        // the name first: `launcher` is a folder of the current one too, sometimes
        let mut these: Vec<_> = all().into_iter().filter(|p| p.name == name || p.folder == paths::sdk().join(name)).collect();
        if these.is_empty() {
            these = Path::new(name).canonicalize().map(|f| programs(&f)).unwrap_or_default();
        }
        if these.is_empty() {
            return Err(format!("no program {name:?}; there are {}", all().iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(" ")));
        }
        found.extend(these);
    }
    Ok(found)
}
fn one(args: &[String], command: &str) -> Result<Source> {
    let name = args.first().ok_or_else(|| format!("{command}: which program?"))?;
    find(&[name])?.into_iter().next().ok_or_else(|| "no program".into())
}

fn make(programs: &[Source]) -> Result {
    let mut failed = Vec::new();
    for p in programs {
        // Cargo builds only what changed; the program is then made again from what was linked, in case its file was replaced meanwhile.
        let made = paths::succeed(paths::cargo(&p.folder).args(["build", "--bin", &p.name])).and_then(|_| {
            if p.linked()?.symbols.iter().any(|s| s.name.contains("STK39_TABLE")) {
                tables::tables(false)?;
            }
            link::finish(&paths::linked(&p.name), &p.folder, &p.name)?;
            let file = Program::load(&p.file())?;
            println!("{}: {} KB, build {}", paths::shown(&p.file()), std::fs::metadata(p.file()).map_or(0, |m| m.len() / 1024), file.build_id);
            Ok(())
        });
        if let Err(why) = made {
            eprintln!("vpc: {}: {why}", p.name);
            failed.push(p.name.as_str());
        }
    }
    if failed.is_empty() { Ok(()) } else { Err(format!("not built: {}", failed.join(" "))) }
}
pub fn build(args: &[String]) -> Result {
    make(&find(&args.iter().map(String::as_str).collect::<Vec<_>>())?)
}

fn start(file: &Path, args: &[String]) -> Result<i32> {
    let camera = args.iter().any(|a| a == "--camera");
    let mut args: Vec<String> = args.iter().filter(|a| *a != "--camera").cloned().collect();
    if camera {
        args.insert(0, file.display().to_string());
        return crate::usb::run("launch", &args).unwrap_or_else(|| Err("no launch command".into()));
    }
    let emu = paths::root().join("emu");
    paths::succeed(paths::cargo(&emu).args(["build", "--release", "--quiet", "-p", "vpcemu"]))?;
    paths::status(std::process::Command::new(emu.join("target/release/vpcemu")).arg(file).arg("--root").arg(paths::root()).args(args))
}
fn copy(from: &Path, to: &Path) -> Result {
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    paths::write(to, &paths::read(from)?)
}
/// Not one that was never there, unless asked: those that write the flash are not kept.
pub fn publish(args: &[String]) -> Result {
    let new = args.iter().any(|a| a == "--new");
    let names: Vec<_> = args.iter().map(String::as_str).filter(|a| *a != "--new").collect();
    if names.is_empty() {
        return Err("publish: which programs?".into());
    }
    let programs = find(&names)?;
    if let Some(p) = programs.iter().find(|p| !new && !paths::image(&p.name).exists()) {
        return Err(format!("{} is not in images/ (--new puts it there); nothing was copied", p.name));
    }
    for p in &programs {
        let program = Program::load(&p.file()).map_err(|why| format!("{why} (vpc build {} makes it)", p.name))?;
        copy(&p.file(), &paths::image(&p.name))?;
        println!("{}: build {}", paths::shown(&paths::image(&p.name)), program.build_id);
    }
    Ok(())
}
pub fn fill() -> Result {
    for p in all().iter().filter(|p| !p.file().exists() && paths::image(&p.name).exists()) {
        copy(&paths::image(&p.name), &p.file())?;
        println!("{}: not built here, the one of images/", paths::shown(&p.file()));
    }
    Ok(())
}

pub fn run(args: &[String]) -> Result<i32> {
    let program = one(args, "run")?;
    make(std::slice::from_ref(&program))?;
    start(&program.file(), &args[1..])
}
/// `cargo run`: Cargo gives the linked file, whose program is in its folder's build/.
pub fn run_linked(args: &[String]) -> Result<i32> {
    let (linked, rest) = args.split_first().ok_or("run-linked: this is for Cargo to call")?;
    let folder = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").ok_or("run-linked: this is for Cargo to call")?);
    let name = Path::new(linked).file_name().unwrap_or_default().to_string_lossy().into_owned();
    link::finish(Path::new(linked), &folder, &name)?;
    start(&folder.join("build").join(format!("{name}.elf")), rest)
}

pub fn size(args: &[String]) -> Result {
    let symbols = args.iter().any(|a| a == "--symbols");
    let programs = find(&args.iter().map(String::as_str).filter(|a| *a != "--symbols").collect::<Vec<_>>())?;
    println!("{:12} {:>9} {:>9} {:>9} {:>9} {:>9} {:>9}   KB", "", "file", "code", "constants", "variables", "cleared", "heap");
    for p in programs {
        let Ok(linked) = p.linked() else {
            println!("{:12} not built here", p.name);
            continue;
        };
        let kb = |bytes: u32| format!("{:.1}", bytes as f32 / 1024.0);
        let total = |wanted: &dyn Fn(&crate::elf::Section) -> bool| kb(linked.loaded().into_iter().filter(|s| wanted(s)).map(|s| s.size).sum());
        let heap = linked.symbol("__heap_start").zip(linked.symbol("__heap_end")).map_or(0, |(a, b)| b.address - a.address);
        let file = std::fs::metadata(p.file()).map_or(0, |m| m.len() as u32);
        println!(
            "{:12} {:>9} {:>9} {:>9} {:>9} {:>9} {:>9}",
            p.name,
            kb(file),
            total(&|s| s.code && !s.empty),
            total(&|s| !s.code && !s.write && !s.empty),
            total(&|s| !s.code && s.write && !s.empty),
            total(&|s| s.empty && !matches!(&*s.name, ".stack" | ".heap" | ".noinit")),
            kb(heap)
        );
        if symbols {
            let mut biggest: Vec<_> = linked.symbols.iter().filter(|s| s.section.is_some_and(|n| linked.sections[n].alloc)).collect();
            biggest.sort_by_key(|s| std::cmp::Reverse(s.size));
            for s in biggest.iter().take(25) {
                println!("    {:>9} {:10} {}", s.size, s.section.map_or("", |n| &linked.sections[n].name), s.name);
            }
        }
    }
    Ok(())
}

pub fn disasm(args: &[String]) -> Result<i32> {
    let program = one(args, "disasm")?;
    paths::status(paths::binutil("objdump")?.args(["-d", "-C"]).arg(program.folder.join("build").join(format!("{}-linked.elf", program.name))))
}
pub fn symbol(args: &[String]) -> Result {
    let [_, name] = args else { return Err("symbol PROGRAM NAME".into()) };
    let linked = one(args, "symbol")?.linked()?;
    let found: Vec<_> = linked.symbols.iter().filter(|s| !s.undefined && s.name.ends_with(name.as_str())).collect();
    match found[..] {
        [s] => println!("{:08x}", s.address),
        [] => return Err(format!("no name ends in {name}")),
        _ => return Err(format!("several names end in {name}: {}", found.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", "))),
    }
    Ok(())
}

/// Every name of the code, by address, as `nm` lists them.
pub fn symbols(args: &[String]) -> Result<i32> {
    let program = one(args, "symbols")?;
    paths::status(paths::binutil("nm")?.args(["-C", "-n", "--defined-only"]).arg(program.folder.join("build").join(format!("{}-linked.elf", program.name))))
}

/// Tests that run on this computer. Not from rust-sdk/, whose Cargo configuration is the camera's.
pub fn test(args: &[String]) -> Result {
    let default = ["tools/vpc", "tools/usb", "emu/core", "rust-sdk/ladder-test", "rust-sdk/drive/core", "rust-sdk/windup/core", "rust-sdk/pagaille/core", "rust-sdk/fat", "rust-sdk/jt5295/examples/webcam/host-test"].map(|f| paths::root().join(f));
    let given: Vec<_> = args.iter().map(|a| Path::new(a).canonicalize().map_err(|e| format!("{a}: {e}"))).collect::<Result<_>>()?;
    for folder in if given.is_empty() { &default[..] } else { &given[..] } {
        println!("{}", paths::shown(folder));
        paths::succeed(paths::cargo(&paths::root()).args(["test", "--release", "--quiet", "--manifest-path"]).arg(folder.join("Cargo.toml")))?;
    }
    Ok(())
}
