# A pure-Rust SDK, and standard embedded Rust tooling, for the JT5295

> **Done on 2026-12-24.** Our programs have no C any more: `jt5295` (drivers), `fat` (files), `apx` (library) and `cargo vpc` ([../tools/vpc/README.md](../../../tools/vpc/README.md)) took the place of the C SDK, bindgen and the Makefiles. What follows is the study made before, on 2026-12-20.

2026-12-20. Desk study, no toolchain run: the macOS toolchain workflow (`.github/workflows/rust-toolchain-macos.yml`, run
50685315264) was still building when this was written, so **no experiment from this note was compiled or run**. Everything below was
read in sources (paths and URLs given) or is marked *inferred*. It builds on [REPORT.md](REPORT.md) and [NOTES.md](NOTES.md). Nothing
touched the camera, USB, git or `.github/`.

Sources read for this note (downloaded into the scratchpad, not kept): rustc_codegen_gcc at `43c8b8dc` (2026-12-20, the same commit
the earlier study used), rust-lang/rust at `47a8f579` (2026-12-20, sparse checkout of `compiler/rustc_target`,
`rustc_codegen_ssa/src/{mir,back}`, the target-tier policy), and from crates.io: portable-atomic 1.15.0, critical-section 1.2.0,
usb-device 0.3.3, embassy-usb-driver 0.3.0, musb 0.3.1, usbd-storage 4.0.0, usbd-audio 0.4.0, embedded-sdmmc 0.10.0, fatfs 0.3.6,
zune-jpeg 0.5.17, jpeg-encoder 0.7.1, defmt 1.2.0, defmt-rtt 1.3.1, embassy-executor 0.10.0, rtic 2.4.0, tock-registers 0.12.0,
talc 5.2.0, embedded-alloc 0.7.0.

Compiler routes considered: rustc only (the owner's choice). gccrs was set aside by the owner and is not discussed.

## Verdicts

**1. A pure-Rust SDK is feasible; no part is a real blocker.** The "leave in C" list of the earlier study does not survive a close
look, for three reasons it did not weigh:

- **The SDK has no interrupts.** It is polled throughout and keeps the interrupt mask closed (`emu/README.md`; `startup.S` clears
  the vendor IRQ bit; `research/evidence.md`: SPR `0x4800` bit 15 "disabled during takeover"). So there is no vector table to
  write, no interrupt-safe driver design, and critical sections are trivially sound. This removes most of what makes a bare-metal
  runtime hard.
- **There is a small USB driver that is not TinyUSB.** `src/usb.c` (243 lines, `USB_STACK=legacy`) is a complete polled
  vendor-class device that serves the APXD debug link on its own; with `debug.c` (198) it is everything `apxd.py`, `ramlaunch.py`
  and `ramlaunch.py` need. Porting 441 lines is days, not months. TinyUSB is only needed for mass storage, UVC and UAC, and for
  those the Rust ecosystem has a Mentor-MUSB driver (`musb` crate) and `usb-device` class crates.
- **The "hard" assembly is small and `global_asm!` handles it.** `clock_pair.S` (62 lines), `hwmuldiv.S` (61), `startup.S` (42),
  the exception stub (20 lines of inline asm in `exception.c`) and the ROM jump (25 lines in `runtime.c`) can be pasted into
  `global_asm!`/`asm!` and go through the same GNU assembler, so the clock routine's aligned 28-byte block comes out byte-identical
  (*inferred*; `tools/check_clock_elf.py` can check it on the Rust ELF).

The real costs are elsewhere: **every driver must be re-verified on the camera** (the emulator models no USB host, no SD, no sensor,
no printer), and the **filesystem** (FatFs gives LFN, exFAT, mkfs; no Rust crate gives all three in `no_std`). Estimate for parity
with what the C SDK does on this board: **about 45 to 70 working days**, of which the first useful image (hello + screen + keys +
USB log) is **about 8 to 12 days**.

**2. Standard tooling: most of it works now, with two hard limits.** Cargo-native builds (build-std, `build.rs` linker script, a
cargo runner) work with the stand-in target today, with one wart (rustc cannot link a `[[bin]]`; a static library or a linker
wrapper is needed). A runtime crate in the style of `cortex-m-rt`, a register crate over SPRs (`tock-registers` custom backend, or
`chiptool`-style generated code with an SPR `common.rs`), `embedded-hal` 1.0, `critical-section` + `portable-atomic`, embassy
(spin executor) and `defmt` over the APXD log ring all fit. The limits:

- **No LLVM back end**, so the rustc in use is rustc + rustc_codegen_gcc: a nightly with a self-built cross libgccjit, rebuilt at
  each bump (rustup never ships a cross libgccjit). Nothing LLVM-only works (probe-rs, `llvm-objcopy`; use the GCC binutils).
  No active OpenRISC LLVM effort exists (newest: a personal LLVM 17 port, 2023), so rustc_codegen_gcc is the only rustc route.
- **A built-in `or1k` target is a small rustc patch** (~200 lines with inline asm), but upstreaming a JT5295 target first needs the
  171-line GCC patch accepted upstream in GCC; a *generic* `or1k-unknown-none-elf` looks admissible under the tier-3 policy.

## Part 1: the SDK, part by part

C sizes are line counts of `appotech-sdk/src` (this board's copy). Effort is working days for one person who knows Rust and has
the research notes, including emulator checks where the emulator models the part, **excluding** the owner's on-camera test sessions.
Risk = chance that the Rust version needs extra hardware investigation beyond porting what C already does.

| Part | C (lines) | Rust route | Crates | Hand-written | asm | Days | Risk |
|---|---|---|---|---|---|---|---|
| Start-up, `.data`/`.bss`, caches, heap (`startup.S`, `runtime.c`) | 331 | runtime crate (`cortex-m-rt` style) | allocator: `talc` or `embedded-alloc` | init order, boot context, ROM hand-back (`apx_bootrom`: SPR sequence + cache flush + jump) | `global_asm!` entry (42 lines), `asm!` cache ops and ROM jump | 2–3 | low: copy of a working sequence |
| Clock switch (`clock.c`, `clock_pair.S`) | 151 | Rust logic + the 3 asm routines verbatim | — | profile checks, USB detach before relock | `global_asm!` of `clock_pair.S` as is | 1 | low if bytes are checked with `check_clock_elf.py` |
| Multiply/divide (`hwmuldiv.S`) | 61 | `global_asm!` defining `__mulsi3`… | — | — | yes | 0.5 | low; check which definition wins over `compiler_builtins` (the earlier study saw the SDK's win) |
| Exceptions (`exception.c`) | 118 | slot patcher + asm stub + Rust reporter | — | crash record at `0x3400`, slot words | `global_asm!` stub (20 lines) | 1 | low |
| Watchdog, power (PM chip), battery | 323 | plain Rust over SPRs | — | all | no | 2 | low |
| GPIO, ADC, buttons | 204 | `embedded-hal` `OutputPin`/`InputPin`; key ladder decoder | `embedded-hal` 1.0 | all | no | 1.5 | low |
| UART | 87 | `embedded-io` `Write`, `core::fmt::Write` | `embedded-io` | all | no | 0.5 | low |
| Display, byte path + panel table (`display_st7789.c`, `panel.inc`) | 522 | driver + `DrawTarget` | `embedded-graphics` (already run on this target) | bus set-up, reset, panel init | no | 2 | low: emulator models it |
| Display, compositor DMA NV21 (`display.c`) | 471 | driver with owned DMA buffers | — | all; cache clean/invalidate | `asm!` cache ops (shared with runtime) | 3 | medium: board-specific stride/format details |
| Audio + microphone | 427 | ring-buffer drivers | — | all | no | 3 | medium (DOOM's copy has gapless streaming this one lacks) |
| **USB debug device + APXD** (`usb.c`, `debug.c`) | 441 | port of the legacy driver, one vendor interface | none needed | all | no | 3–4 | medium: **untestable in the emulator** (no host modelled); on-camera sessions needed |
| USB composite: MSC, UVC, UAC (`src/tusb`, 2,158 + TinyUSB ~6,000) | 2,158 + TinyUSB | `usb-device` `UsbBus` for this core (fork of `musb` or new), class crates | `usb-device` 0.3, `usbd-storage` 4.0 (MSC/SCSI), `usbd-audio` 0.4 (UAC 1); **no UVC crate** (`usbd-video` is an empty 0.0.0) | bus driver ~800 lines (byte SPRs, packet RAM at `0x8000`, length latch `0x9844`), UVC class ~300 lines | no | 10–14 | **high**: EP2..6 FIFO sizes unmeasured, isochronous never done in C either (`research/usb-musb.md`) |
| SD controller (`sd.c` + storage glue) | 597 + 673 | `BlockDevice` over the native controller | `embedded-sdmmc` (FAT16/32 only) or `fatfs` | command engine, DMA, 1/4-bit | no | 5–7 | medium |
| Filesystem (FatFs: LFN, exFAT, mkfs on) | FatFs ~7,300 | `embedded-sdmmc` 0.10 | see right | exFAT and mkfs, if wanted | no | 0–10 | **the real gap**: `embedded-sdmmc` has FAT16/32, LFN *read/open* only, no exFAT, no format; `fatfs` 0.3.6 (2023) needs `alloc` for LFN, no exFAT. A 64 GB exFAT card is not accepted by the stock firmware anyway (AGENTS.md) |
| JPEG, hardware engine (`jpeg.c`, tables, `image.c`) | 766 | register-sequence driver | software fallback: `zune-jpeg` 0.5 (decode, `no_std`+`alloc`, `default-features = false`), `jpeg-encoder` 0.7 (`no_std`+`alloc`) | engine set-up, tables into SRAM `66000..` | no | 4–5 | medium: replaces stb_image too |
| Camera/sensors (`camera.c`, sensor table, I2C) | 918 | `embedded-hal` `I2c` over the hardware controller, sensor driver | `embedded-hal` | all; this board's select lines (PD1, `8868` bit 12) | no | 6–8 | high, but the same in C: **no image captured on this board yet** |
| SPI flash, SPI boot, overlays, app launch | 594 | `embedded-storage` `NorFlash` | `embedded-storage` | all | small trampoline | 4 | high consequence: flash writes need the owner's go-ahead; not needed for RAM images |
| Trace ring, boot marks | 205 | optional; `defmt` covers logging | — | — | no | 1 | low |
| Printer | 683 (Silvergear) | new driver for this board in any case | — | all | no | (separate work, `printer2/`) | high, same in C |

Totals: the parts needed for "hello + screen + keys + USB log" (rows 1–8 and the USB debug row) are **about 14 to 17 days of
porting** in the table's terms; the plan below gets a first image sooner by doing only what that image uses. The whole table
without printer and without exFAT/mkfs: **about 45 to 55 days**; with a home-made exFAT and mkfs, about 60 to 70.

### Inline and global assembly through rustc_codegen_gcc (read in its source)

`src/asm.rs` of rustc_codegen_gcc `43c8b8dc`:

- **`asm!` works with register classes only.** `reg_class_to_gcc` maps the stand-in's `Sparc(reg)` class to the GCC constraint
  `"r"` (line 820), and GCC's or1k port then picks real registers, so `in(reg) x` / `out(reg) y` are fine (the earlier study
  assembled `l.mfspr`/`l.mtspr` this way). **Explicit registers panic**: `explicit_reg_to_gcc` handles X86, Arm, AArch64, M68k and
  Mips only, `_ => unimplemented!()` (line 711). So `in("r3") x` is a compiler crash with the stand-in; a real `Or1k`
  architecture would need a line in that match. Nothing above needs it (code that needs fixed registers is whole functions →
  `global_asm!`).
- `clobber_abi("C")` would expand to SPARC register names (rustc's `asm/sparc.rs`), which GCC's or1k port does not know:
  *inferred* to fail; list clobbers by hand or use `global_asm!`.
- `asm!` on SPARC needs `#![feature(asm_experimental_arch)]` (`rustc_ast_lowering/src/asm.rs`, read via the GitHub API): nightly
  only, which this toolchain is anyway.
- **`global_asm!` is supported**: the template goes to libgccjit's `add_top_level_asm` wrapped in `.pushsection .text` /
  `.popsection` (lines 956–1075). `const` and `sym` operands are substituted. Caveat: everything from `//` to end of line is
  removed as a comment, so never write `//` inside an asm string (OpenRISC comments are `#`).
- **Naked functions** are lowered by `rustc_codegen_ssa/src/mir/naked_asm.rs` to global asm with ELF `.type …,@function`
  directives, which binutils for or1k accepts (*inferred*: not compiled).
- `asm goto` (`label` operands) and `noreturn` are implemented (lines 320, 611).

### Interrupts and the exception model

- Exception slots are 16 bytes at address = vector number in on-chip SRAM (`0x20` bus error … `0xe0` trap); the SDK patches 11 of
  them at run time with a 4-instruction jump to one handler (`exception.c`). `0x50` and `0x80`, the standard tick-timer and
  external-interrupt vectors scaled down, are left alone (*inferred* from the slot list). A Rust runtime does the same: a slot
  table, one `global_asm!` stub that saves `r1`/`r2`/`r9` and the EPCR/EEAR/ESR SPRs to `0x3400` and calls an `extern "C"` Rust
  reporter.
- Interrupt delivery is **not documented**: the USB enable bit (SPR `0x4800` bit 15) and status bit 1 of SR are the only facts
  (`research/evidence.md`); the stock firmware has a frame ISR (`research/display.md`). Neither the emulator nor the C SDK uses
  interrupts. So RTIC (backends only for Cortex-M and some RISC-V, `rtic-2.4.0/Cargo.toml`) is out, and so is an interrupt-driven
  embassy executor, until someone reverse-engineers the interrupt controller. Not a blocker: everything works polled.

### What the earlier "leave in C" list becomes

| Earlier reason | What the sources show |
|---|---|
| "TinyUSB and its 765-line port have no Rust equivalent for this controller" | The debug link does not need TinyUSB (`usb.c`). The core is a Mentor MUSB (`research/usb-musb.md`: CONFIGDATA `0x1b`), and the `musb` crate (0.3.1, 2026-08) implements both `usb-device` and `embassy-usb-driver` for MUSB cores, including a shared-FIFO variant. Its register layer (`src/prebuilds/common.rs`) is a volatile pointer; here registers are bytes at SPR `0xa000+4*offset` and packets go through packet RAM at `0x8000` with a vendor length latch, so it needs a fork of that layer and of the FIFO paths, or a new ~800-line `UsbBus`. |
| "FatFs and the SD driver" | SD: 597 lines of register sequences, same work in either language. FatFs: real gap only for exFAT/mkfs (see the table). |
| "the hardware JPEG path" | Register sequences plus tables (766 lines); `zune-jpeg`/`jpeg-encoder` cover the software side, replacing stb_image. |
| "the clock switch (assembly with a verified byte layout)" | `global_asm!` with the same text, checked by the existing script. |
| "A generated register crate is not possible" | True for svd2rust. Not for a hand-written register map (see Part 2). |

## Part 2: standard embedded Rust tooling

### A real target instead of the SPARC stand-in

What it takes in rustc (read at `47a8f579`):

- `Arch` enum (`compiler/rustc_target/src/spec/mod.rs:1770`) has no or1k. A JSON `"arch": "or1k"` becomes `Arch::Other`, which
  is what panics in call-convention lowering (`callconv/mod.rs`, around line 805).
- A patch needs: an `Or1k` variant; `callconv/or1k.rs` (the rules the earlier study verified: aggregates indirect both ways,
  scalars direct; `sparc.rs` is 99 lines, `xtensa.rs` 138); `asm/or1k.rs` with a `reg` class and `r0..r31` (m68k's is 82 lines) plus
  the matching lines in rustc_codegen_gcc's `asm.rs`; `object_architecture` returning `None` (as wasm/nvptx do,
  `spec/mod.rs:3034`), which also **removes the `[[bin]]` link failure**: the stray object is written by `create_object_file`
  (`rustc_codegen_ssa/src/back/metadata.rs:200`), which returns early when the architecture is unknown. About 200 lines; then rustc
  and rustc_codegen_gcc are built from source instead of using a nightly (hours, on CI, not on the owner's Mac).
- **Can a built-in target be upstreamed?** Tier 3 needs a named maintainer, no license issues, no breakage, and that the target
  "produce assembly using at least one of rustc's supported backends … Having support in a fork of the backend is not sufficient,
  it must be upstream in the version of the backend that ships with rustc" (`src/doc/rustc/src/target-tier-policy.md`, around
  line 275). rustc_codegen_gcc is in-tree and ships (rustup component `rustc-codegen-gcc`, x86_64 Linux,
  <https://rust-lang.github.io/rustup-components-history/index.html>); GCC upstream has or1k. So a **generic
  `or1k-unknown-none-elf`** (big endian, standard ABI) looks admissible. A **JT5295 target** (`-mappotech`: little endian, inert
  branch slots) is not, until `gcc-jt5295.patch` (171 added lines in `gcc/config/or1k` and libgcc) and the binutils patch are
  accepted upstream. Precedent for a target whose working back end lived in a fork: the Xtensa targets
  (`platform-support/xtensa.md`: "install the Xtensa enabled Rust channel", github.com/esp-rs/rust). No precedent was found for a
  target that builds only with the GCC back end.
- **What `cfg(target_arch = "sparc")` breaks today**: in the crates read, only portable-atomic mentions SPARC, in a mask used by its
  asm-based sub-word paths (`src/utils.rs:561`), which the critical-section fallback below does not use; defmt-rtt, embassy-executor,
  usb-device, embedded-sdmmc, fatfs, critical-section have no SPARC branch. The earlier study built `core`, `alloc`,
  `compiler_builtins` and embedded-graphics. Not scanned: the full dependency tree of every crate in the plan; do it with
  `grep -rn 'target_arch = "sparc"'` over the cargo registry once the tree is fixed.

### Cargo-native builds

- `.cargo/config.toml`: `[build] target = "or1k-appotech-none.json"`, `[unstable] build-std = ["core", "alloc"]`,
  `json-target-spec = true`, `rustflags = ["-Zcodegen-backend=…", "-Cllvm-args=-mappotech", …]`, `[env] CG_GCCJIT_LIBRARY_PATH`.
  This replaces the Makefile's long command line (REPORT.md's appendix, in Git up to `c01611e`). Not tried.
- Linker script from `build.rs` (`cargo:rustc-link-arg=-Tmemory.ld`), as `cortex-m-rt` does; the runtime crate owns `ram.ld`'s
  layout.
- `[[bin]]` needs the real target (above), or a linker wrapper that drops rustc's SPARC-tagged symbols object before calling
  `or1k-appotech-elf-gcc` (*inferred*, untested; that object only pins exported symbols, which the linker script's `KEEP` can do).
- **Runner**: `runner = "rust-sdk/tools/run.sh"` that writes the manifest (`tools/manifest.py`) and runs `emu` by default, or
  `tools/ramlaunch.py` behind an explicit flag; ramlaunch is "ask the owner each time", so the default must be the emulator.

### Runtime crate, register crate, HAL

- **Runtime crate** (`jt5295-rt`): `_start` in `global_asm!`, `.data`/`.bss`/`.extra_bss` init, cache enable, exception slots,
  `#[entry]`, a `#[panic_handler]` helper, `__mulsi3` and friends, the ROM hand-back. Modelled on `cortex-m-rt`/`riscv-rt`;
  ~500 lines. Must keep the launch contract the tools rely on (`apx_boot_context`, protected RAM windows, the APXD BOOTROM
  hand-back sequence of `runtime.c`) or `ramlaunch.py`'s "send it back to the loader" breaks.
- **Register crate**: svd2rust cannot be adapted (it emits memory-mapped `RegisterBlock`s), and there is no SVD anyway. Two
  routes that work with SPRs:
  1. `tock-registers` 0.12 with a custom backend: its `Readable`/`Writeable` traits only need `get`/`set` (doc example in
     `src/interfaces.rs`); this is how Tock's RISC-V CSR crate works. One `struct Spr<const N: u16, R>` implementing them with
     `l.mfspr`/`l.mtspr`, plus `register_bitfields!` for the fields in `research/*.md`.
  2. `chiptool`/`yaml2pac` generated code (what `musb` uses): register maps in YAML, generated accessors, and a replaced
     `common.rs` whose `Reg::read`/`write` do SPR accesses with the "address" being the SPR number. Better for a big map
     (USB, compositor, JPEG), and it would let the `musb` crate's code run on this core.

  Either way the register map is written by hand from the research notes (20 notes, 3,400 lines) and the C drivers: about 3 to 5
  days for the registers the drivers use. Register access behind a trait also lets host tests drive the emulator's peripheral
  models (NOTES.md section 4).
- **embedded-hal 1.0**: `OutputPin`/`InputPin` (GPIO, with ownership of pins: the printer strobe, PE15, the shared PD13/PD15),
  `DelayNs` (32 kHz counter SPR `0x9804`), `I2c` (sensor bus), `SpiBus` (flash), `embedded-io` (UART), `embedded-storage`
  (flash), `BlockDevice` (SD). All plain traits; nothing target-specific.

### Atomics, critical sections, async

- The target says `"atomic-cas": false`, so `target_has_atomic` is unset and only load/store atomics exist
  (`library/core/src/sync/atomic.rs` keys on `target_has_atomic_load_store`); `alloc::sync::Arc` is unavailable.
- **portable-atomic**: `unsafe-assume-single-core` is not available for this architecture (its interrupt-disable code exists for
  Arm, AVR, MSP430, RISC-V, Xtensa only: `src/imp/interrupt/mod.rs`; otherwise a `compile_error!`, `src/lib.rs:470`). Its
  **`critical-section` feature** works on any target: provide `critical_section::set_impl!` in the runtime crate. Since nothing
  is interrupt-driven, the implementation can be a no-op (sound only while no interrupt or second core exists; *inferred* from the
  SDK being polled) or clear/restore SR's interrupt-enable bits.
- usb-device only uses `AtomicPtr` load/store (`src/bus.rs:185`, `src/endpoint.rs:139`); embassy-executor falls back to
  `state_critical_section.rs` and a critical-section run queue without CAS (`src/raw/mod.rs:18`, `run_queue.rs:11`); defmt-rtt
  takes a critical section (`src/lib.rs:168`). So the whole stack works on load/store atomics + critical-section.
- **embassy**: feasible with `platform-spin` (arch-independent busy-poll executor, `src/platform/spin.rs`; `executor-interrupt` is
  refused there), an `embassy-time-driver` over the 14-bit 32 kHz counter (polled, must be read at least every 0.5 s as
  `apx_ticks` does), and drivers written as `poll_fn` futures over status registers. Gives `async` drivers and `embassy-usb` (via
  `musb`'s `embassy-usb-driver` impl, which only needs its `on_interrupt` called from the spin loop). **RTIC: not feasible** (no
  backend for this core, and no known interrupt controller).

### Logging and debugging

- **defmt**: a `#[defmt::global_logger]` that appends encoded frames to the existing 4 KB log ring (or a second ring), read with
  `apxd.py logs` and decoded on the Mac by `defmt-print` with the ELF; on the emulator, the same bytes over the UART. defmt itself
  needs no CAS. The plain-text log ring and the `RUST PANIC` path from the earlier example stay. Needs `.defmt` sections in the
  linker script.
- **probe-rs**: no equivalent; there is no JTAG path known for this camera (NOTES.md section 5), and probe-rs has no OpenRISC
  support. The equivalents are `apxd.py` (memory/SPR read and write over USB, logs) and emu (`--trace`, `-vv`). A GDB stub over
  APXD is conceivable (*inferred*; no or1k GDB is built in the toolchain).

### The back-end question (rustc only)

- **rustc + rustc_codegen_gcc** (in use): rustup ships the component for x86_64 Linux hosts with a host libgccjit only; a cross
  libgccjit is always self-built (as the CI workflow does), and rebuilt on each nightly bump.
- **rustc + an LLVM OpenRISC back end: no active effort exists, so this route stops here.** Evidence (checked 2026-12-20): no
  OpenRISC target in upstream LLVM (earlier study, LLVM 24 `main`); no RFC or patch for one found on LLVM Discourse or the mailing
  lists; on GitHub the newest work is <https://github.com/simonpcook/or1k-llvm-project> (branch `mc/llvm-17`, last commit
  2023-10-06, a personal port to LLVM 17 with no little-endian mode in `OR1K.td`), and <https://github.com/openrisc/llvm-or1k> was
  last pushed 2018-04-06 (both read via the GitHub API). rustc needs LLVM ≥ 22 (`src/bootstrap/src/core/build_steps/llvm.rs`:
  "need >=22"). Nothing maintained to build on; not estimated further.

## Proposed roadmap

Milestone A, **"hello + screen + keys + USB log", pure Rust** (8–12 days):

1. (1 day) Cargo-native skeleton: `.cargo/config.toml`, `build.rs` linker script, static library plus link step (or the `[[bin]]`
   wrapper); runner into emu. Reuse the CI toolchain artifact.
2. (2–3 days) `jt5295-rt`: start-up, `.data`/`.bss`, caches, `hwmuldiv` and `clock_pair` in `global_asm!`, clock init, watchdog,
   exception slots and crash record, critical-section impl, allocator, panic handler. **Check in emu**, and run
   `check_clock_elf.py` on the ELF.
3. (1–2 days) Register crate for the parts in use (tock-registers backend first; small), GPIO/ADC/keys, UART console, the PM chip
   writes needed by the power sequence and backlight.
4. (2 days) Display byte path and panel table, `DrawTarget`. **Emulator screenshot** must match the C SDK's colour bars.
5. (3–4 days) USB debug device + APXD in Rust, a port of `usb.c` and `debug.c` (not TinyUSB), same VID/PID and protocol, with
   the log ring. The emulator cannot test it: first add a small host model to emu (port `appotech-sdk/tests/usb_model.c`'s
   scripted host), then **one on-camera session with the owner's go-ahead** (`ramlaunch.py`, then `apxd.py info`/`logs`/`reboot`).

Milestone B, peripherals that already work in C (15–20 days): DMA display path, audio, `defmt` logger over APXD, embassy spin
executor and time driver (optional), SD `BlockDevice` + `embedded-sdmmc`, hardware JPEG + `zune-jpeg`.

Milestone C, the hard parts (20–30 days): `UsbBus` (fork `musb` with an SPR register layer and packet-RAM FIFO, or write one),
MSC with `usbd-storage`, UVC class by hand, UAC with `usbd-audio`; measure EP2..6 FIFOs first (the open item of
`research/usb-musb.md`). Sensors and printer in Rust (no C driver for this board either). exFAT/mkfs only if needed.

In parallel, low priority: the `Or1k` rustc patch (1–2 days plus CI builds), and the two rustc_codegen_gcc fixes plus the
explicit-register line in `asm.rs` offered upstream.

The hybrid route of REPORT.md remains the cheaper way to *use* Rust on the camera now (bindings to a C SDK that works). The pure
route pays for itself if the goal is owning the whole stack in Rust, host-testable drivers, or a cargo-only build.

## Verified, inferred, not done

- **Read in sources** (paths above): rustc_codegen_gcc's asm support and its gaps; rustc's `Arch`, call-convention, object-file
  and tier-3 rules; the crates' atomics and feature requirements; the C SDK's sizes, its polled design, the legacy USB driver, the
  assembly files; the GCC patch size.
- **Read on the web** (URLs above): OpenRISC LLVM repositories, rustup component availability, rustc's LLVM floor.
- **Inferred, not tried**: that the `global_asm!` copies assemble byte-identically; that naked functions work; that a linker wrapper
  makes `[[bin]]` work; that a no-op critical section is sound here; that the `musb` crate can be bent to this core; every effort
  figure; the meaning of vectors `0x50`/`0x80`.
- **Not done**: any compilation or emulator run (the CI toolchain was not ready); nothing on the camera.
