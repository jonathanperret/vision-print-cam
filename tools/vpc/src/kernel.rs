//! The launcher's kernel: a program of its own, linked first and by itself, then put in the launcher as it is (rust-sdk/launcher/README.md).
//! rust-sdk/launcher/build.rs calls this.
use crate::{Result, check, elf::Linked, paths};
use std::path::Path;

/// What the menu calls.
const CALLS: [&str; 10] = [
    "kernel_mount",
    "kernel_open_folder",
    "kernel_next",
    "kernel_find",
    "kernel_read",
    "kernel_check",
    "kernel_check_more",
    "kernel_returned",
    "kernel_shown",
    "kernel_card_off",
];

/// Writes in `out`: kernel.o, its contents in a section .kernel, and kernel-names.ld, the addresses of its functions.
pub fn build(out: &Path) -> Result {
    let folder = paths::sdk().join("launcher/kernel");
    let target = paths::sdk().join("target/kernel");
    // With the instructions that hold a small number, which the stock firmware uses throughout: a tenth less code.
    let flags = format!("target.{}.rustflags=[\"-Cllvm-args=-msfimm\",\"-Cllvm-args=-mshftimm\"]", paths::TARGET);
    paths::succeed(paths::cargo(&folder).args(["build", "--config", "profile.dev.opt-level=\"s\"", "--config", &flags, "--target-dir"]).arg(&target))?;
    let library = target.join(paths::TARGET).join("debug/liblauncher_kernel.a");

    let linked = out.join("kernel-linked.elf");
    let mut ld = paths::binutil("ld")?;
    ld.args(["-EL", "--no-warn-rwx-segments", "--build-id=none", "--gc-sections", "-e", "kernel_start"]).args(CALLS.iter().flat_map(|c| ["-u", c]));
    ld.arg(format!("-T{}", folder.join("kernel.ld").display())).arg(format!("-Map={}", out.join("kernel.map").display()));
    paths::succeed(ld.arg("-o").arg(&linked).arg(&library))?;

    let kernel = Linked::read(paths::read(&linked)?)?;
    check::linked(&kernel, false).map_err(|why| format!("the launcher's kernel: {why}"))?;
    let code = paths::binutil("objdump")?.args(["-d", "--no-show-raw-insn"]).arg(&linked).output().map_err(|e| e.to_string())?;
    check::kernel(&kernel, &String::from_utf8_lossy(&code.stdout))?;

    let start = kernel.symbol("__kernel_start").map_or(0, |s| s.address);
    let mut image: Vec<u8> = Vec::new();
    // the loader is a file of its own, below the kernel
    let (loader, mut there): (Vec<_>, Vec<_>) = kernel.loaded().into_iter().filter(|s| !s.empty).partition(|s| s.address < start);
    paths::write(&out.join("loader.bin"), &loader.iter().flat_map(|s| kernel.data(s).to_vec()).collect::<Vec<u8>>())?;
    for s in there.drain(..) {
        image.resize((s.address - start) as usize, 0);
        image.extend(kernel.data(s));
    }
    paths::write(&out.join("kernel.bin"), &image)?;
    paths::write(&out.join("kernel.s"), format!(".nodelay\n.section .kernel,\"ax\"\n.incbin \"{}\"\n", out.join("kernel.bin").display()).as_bytes())?;
    paths::succeed(paths::binutil("as")?.arg("-EL").arg("-o").arg(out.join("kernel.o")).arg(out.join("kernel.s")))?;

    let ours = |name: &str| matches!(name, "__kernel_start" | "__kernel_end" | "__loader_start") || name.strip_prefix("kernel_").is_some_and(|n| n.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'));
    let names: String = kernel.symbols.iter().filter(|s| !s.undefined && ours(&s.name)).map(|s| format!("{} = {:#010x};\n", s.name, s.address)).collect();
    paths::write(&out.join("kernel-names.ld"), names.as_bytes())
}
