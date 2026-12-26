# Rust on the JT5295: detailed notes

> **Done on 2026-12-24.** Our programs have no C any more: `jt5295` (drivers), `fat` (files), `apx` (library) and `cargo vpc` ([../tools/vpc/README.md](../../../tools/vpc/README.md)) took the place of the C SDK, bindgen and the Makefiles. What it says of the C SDK is history.

Study of 2026-12-20, done in a cloud Linux machine (4 cores). No camera was involved: everything that "runs" below ran in
`emu`. The short version is [REPORT.md](REPORT.md). Each statement says how it was established; "read" means read in the source
named, "run" means done here.

Versions used: rustc `1.103.0-nightly (1e69bab43 2026-12-19)` (toolchain `nightly-2026-12-20`), rustc_codegen_gcc `43c8b8dc`
(2026-12-20), its GCC fork rust-lang/gcc `eb98108f` (2026-12-17, GCC 17.0.0 20261202), the C toolchain of
`appotech-sdk/toolchain/sources.lock.json` (GCC 16.2.1 at `71b50793`, binutils 2.47, picolibc 1.8.12).

## 1. Code generation routes

What the CPU needs from a compiler (read in `appotech-sdk/toolchain/patches/gcc-jt5295.patch`): little endian; no delay slots
(`-fno-delayed-branch`, and the assembler directive `.nodelay`, which sets an ELF flag); multiply, divide and floating point
through library calls. The ABI is otherwise GCC's or1k ABI. Only this patched GCC and binutils know the variant.

### (a) rustc with LLVM: not realistic

- Upstream LLVM has no OpenRISC back end. Read in `llvm/CMakeLists.txt` on `main` (LLVM 24.0.0git, 2026-12-20): the target list is
  AArch64 … XCore, the experimental list ARC, CSKY, M68k, PISA, Xtensa.
  <https://github.com/llvm/llvm-project/blob/main/llvm/CMakeLists.txt>
- The out-of-tree back end <https://github.com/openrisc/llvm-or1k> had its last commit on 2018-04-06 (read with `git fetch`). It
  predates every LLVM that a current rustc accepts. Whether it could leave delay slots empty was not examined.
- rustc has no OpenRISC architecture either: the `Arch` enum in `compiler/rustc_target/src/spec/mod.rs` at `1e69bab43` has no such
  entry, and `rustc --print target-list` has no or1k target (run).
- Effort: port a seven-year-old back end to LLVM 23, add little endian and no-delay code generation, add the rustc target, and
  maintain an LLVM fork and a rustc built against it. Months, and a second compiler whose output would have to be trusted
  alongside GCC's.

### (b) rustc_codegen_gcc with a cross libgccjit from the patched GCC: works, done here

- It requires its own GCC fork (README: "This requires a patched libgccjit"; the commit is in `libgccjit.version`).
  <https://github.com/rust-lang/rustc_codegen_gcc>, <https://github.com/rust-lang/gcc>
- The AppoTech GCC patch, written for GCC 16.2.1, **applies to that fork (GCC 17.0.0) unchanged** (`git apply --check`, run), and the
  fork builds as a cross compiler with `--target=or1k-appotech-elf --enable-languages=jit` (run; 25 minutes on 4 cores next to
  another GCC build).
- Cross-compilation is a supported but thinly tested mode: the project's CI covers one cross target, m68k
  (`.github/workflows/m68k.yml`), and `doc/tips.md` has a section "How to build a cross-compiling libgccjit".
- What had to be worked around or fixed is listed in section 2. The two that matter for the future:
  1. **rustc has no or1k architecture, and an unknown architecture cannot have `extern "C"` functions**: rustc panics with
     `no lowering implemented for or1k` (`rustc_target/src/callconv/mod.rs:820`, run). The target file therefore names another
     architecture whose rules for C calls are the same as GCC's or1k rules. See "The stand-in architecture" below.
  2. Two bugs in rustc_codegen_gcc that no x86-64 or AArch64 user would meet (patch in `patches/`).
- Maturity: the README still calls it "WIP"; it needs a nightly rustc pinned to the day; the libgccjit commit moves with it. Every
  update means rebuilding libgccjit (25 minutes) and re-applying three small patches.
- Risks: a nightly that changes the stand-in architecture's rules; miscompilations nobody else would report for or1k (GCC's or1k
  port itself is the same code the C SDK already relies on, which limits this to the Rust-to-GIMPLE translation).

### (c) Rust to C, then the patched GCC: not tried, not promising

- mrustc (<https://github.com/thepowersgang/mrustc>, README at `a183c7b4`, read 2026-12-20) emits C for GCC. Its README states its
  purpose as bootstrapping rustc, lists x86-64 Linux, x86-64 Windows and macOS as its tested targets, and supports the language up
  to rustc 1.90. It "tends to assume that the code it's compiling is valid" and has "terrible error messages". A 32-bit bare-metal
  target with `-Zbuild-std`-style `core` is outside what it is tested for. Not tried here.
- Other Rust-to-C back ends were not examined.
- It would need no libgccjit, which is its one advantage; route (b) already works.

### (d) gccrs: not ready

- The front end is in the pinned GCC tree (`gcc/rust/` exists in the GCC 16 checkout), so the day it works it costs one more
  `--enable-languages` entry in the existing toolchain build, with no nightly rustc and no stand-in.
- It cannot compile `core` yet. Its reports: March 2026 defines the milestone "embedded Rust compiler" (`no_std` programs that
  depend only on `core`); June 2026 has `core` macro-expanded and name-resolved, with type checking the bottleneck; August 2026
  still describes "getting closer to compiling core". No later report was found (search of 2026-12-20).
  <https://rust-gcc.github.io/2026/04/13/2026-03-monthly-report.html>,
  <https://raw.githubusercontent.com/Rust-GCC/Reporting/refs/heads/main/2026/2026-06-monthly-report.org>,
  <https://gcc.gnu.org/pipermail/gcc/2026-September/248892.html>
- Not built here.

### The stand-in architecture

`or1k-appotech-none.json` says `"arch": "sparc"`. Why this one, and what it does and does not affect:

- rustc decides, per architecture, how each argument of an `extern "C"` function is passed (directly, or by a pointer to a copy);
  the GCC back end then hands GCC a function of scalars and pointers, and GCC applies the real or1k register rules. So the
  stand-in only has to make the same direct-or-pointer decisions as GCC's or1k port.
- GCC's or1k rules (read in `gcc/config/or1k/or1k.cc` and checked in disassembly): every structure argument is passed by reference
  (`or1k_pass_by_reference`); every structure result is returned through a hidden pointer, whatever its size (or1k does not
  override `DEFAULT_PCC_STRUCT_RETURN`; a 4-byte `struct pt` comes back through `r3`, seen in `c_pt_make`); 64-bit integers and
  doubles go directly.
- rustc's 32-bit SPARC rules (`callconv/sparc.rs`, read): aggregates indirect for arguments and results, scalars direct, small
  integers widened to 32 bits. The same decisions.
- Checked at run time in the emulator by the example (`ffi_check.c` against `fn ffi_checks`): ten cases, both directions (64-bit
  arguments mixed with small ones, signed 64-bit result, `double`/`float`, a 4-byte and a 20-byte structure by value, 4-, 8- and
  20-byte structures returned, a variadic call, C calling Rust). All ten agree.
- Side effects: `cfg(target_arch = "sparc")` is true, so a crate with SPARC-specific code would take the wrong branch (none met:
  `core`, `alloc`, `compiler_builtins`, embedded-graphics and its dependencies built and ran). `asm!` accepts SPARC register
  names; with the generic `reg` class the text goes to GCC as it is, and `l.mfspr`/`l.mtspr` assembled correctly (compiled and
  read; since 2026-12-23 `apx/src/spr.rs` does this, run in the emulator). A `[[bin]]` crate cannot be linked by rustc: it writes one small object itself with SPARC's ELF machine
  number and the linker rejects it (run); hence the static library.
- The clean fix is a patch to rustc: an `Or1k` entry in `Arch` and a `callconv/or1k.rs` of about 40 lines with the rules above.
  That means building rustc (and rustc_codegen_gcc against it) instead of using the nightly, or getting the target accepted
  upstream. rustc_codegen_gcc's source already carries comments about an Alpha target on its way into rustc with no LLVM back
  end behind it (`src/gcc_util.rs`), so there is a precedent. Not done here.

## 2. What was built, and every obstacle

Result: `example/` is a `#![no_std]` Rust static library (the task asked for `#![no_main]`; with a library there is no `main`
convention to switch off, the library simply exports `main`) linked with the C SDK's `startup.o`, a copy of sensorid's linker
script and `libappotech.a` for board vision-211646. `shots/hello-emu.log` is the emulator's output, `shots/hello.png` and
`shots/hello-panic.png` the screenshots.

In the order met:

1. **Network**: `sourceware.org`, `gcc.gnu.org` and `ftp.gnu.org` are not reachable from this environment. GCC came from the
   GitHub mirror `gcc-mirror/gcc`, binutils from `gnutools/binutils-gdb` (the mirror appotech-sdk's README names;
   `bminor/binutils-gdb` did not answer). Both by commit, shallow.
2. **picolibc**: `toolchain/build.py picolibc` failed ("expected 2ae376c… found 9d2445c…"): `third_party/picolibc` is a submodule
   of appotech-sdk, and an empty folder made the script skip its own clone. `git submodule update --init third_party/picolibc`.
3. **libgccjit is loaded at run time** from a fixed place in the rustc sysroot; a cross one is given with
   `CG_GCCJIT_LIBRARY_PATH=/path/libgccjit.so` (the README's `LD_LIBRARY_PATH` advice is out of date).
4. **`no lowering implemented for or1k`**: see the stand-in above.
5. **Rust linking the program itself**: rejected object, see above. Changed to `crate-type = ["staticlib"]`; the Makefile links.
6. **Big-endian objects** (the first link was 448 KB too large and would not have run): `-Cllvm-args=-mappotech` reached the
   compiler proper but not the driver, which chooses the assembler's endianness. Fix in rustc_codegen_gcc: machine options (`-m…`)
   also go to the driver.
7. **Variadic calls passed their arguments in registers**; GCC's or1k port wants unnamed arguments on the stack. rustc_codegen_gcc
   built the function type from all the arguments of the call. Fix: only the fixed parameters, as rustc's LLVM back end does.
   Found by the calling-convention check, confirmed in disassembly before and after.
8. **`l.msync`**: GCC's or1k port emits this instruction for every atomic access stronger than `Relaxed`. The emulator treats it
   as illegal and nobody knows whether the chip has it. Patch on the libgccjit side: none under `-mappotech`. The C compiler has
   the same behaviour for C11 atomics and was left as upstream builds it.
9. **128 KB runtime window**: with embedded-graphics the image was 40 KB over. The linker script now puts everything from the Rust
   library in the 768 KB bank, where the UART and USB code already are.
10. A wrong constant in my own 64-bit check, fixed.

Checked on the result (script over the disassembly of the final ELF): the Rust half is 18,260 instructions using only the base
set (no `l.mul`, `l.div`, `l.msync`, no floating-point or atomic instructions); each of its 2,754 jumps and branches is followed by
`l.nop`; no `__atomic_*`/`__sync_*` calls; `__mulsi3` and friends resolve to the SDK's hardware routines (`hwmuldiv.S`).
`memcpy`/`memset` resolve to compiler_builtins' versions, not picolibc's (link order; harmless, not measured for speed).

Also run: `bindgen.sh` (104 functions; its 83 layout assertions compile for the target), and a file with `asm!`, `global_asm!`,
volatile access and atomics (compiled, assembly read).

## 3. SDK shape

Facts about the C SDK (the DOOM submodule's copy at the time, merged into `appotech-sdk` on 2026-12-23): 8,500 lines in `src/` plus TinyUSB and FatFs. The peripherals are not
memory-mapped: they are special-purpose registers reached with `l.mfspr`/`l.mtspr` (`apx_spr_read`/`apx_spr_write` in `soc.h`).
`soc.h` defines no registers at all; register numbers are literals inside the drivers (`0x8000+4*group` in `gpio.c`) and are
documented in `appotech-sdk/research/*.md`. The SDK is polled (`apx_*_poll`, `apx_maintenance`).

- **(i) Bindings (`-sys` crate + safe wrapper).** Works today: bindgen reads the headers with clang's i386 target as a layout
  stand-in. `static inline` helpers need Rust versions. The safe layer would add: one owner per peripheral, `fmt::Write` for the
  console, `embedded_graphics::DrawTarget` over the display (shown in the example), `embedded-hal` traits where they fit
  (`OutputPin`/`InputPin` over `apx_gpio_*`, `DelayNs` over `apx_delay_ms`; there is no general SPI or I2C API in the SDK to wrap).
  Every board fix made in C arrives for free. A few days of work.
- **(ii) Native Rust SDK.** A peripheral access crate cannot be generated: there is no machine-readable register description, and
  svd2rust-style crates assume memory-mapped registers. One would write register tables by hand from the research notes, with SPR
  access through `asm!` (nightly-only `asm_experimental_arch`, and here only by courtesy of the stand-in) or two assembly stubs.
  Then rewrite each driver and re-verify it on hardware, on a board where a wrong pin can energise a print head. Hard to rewrite:
  the USB device driver for TinyUSB (`dcd_apx.c`, 765 lines, plus TinyUSB itself, which has no Rust equivalent for this
  controller; the debug link `apxd.py` depends on it); the clock switch (`clock.c` + `clock_pair.S`, whose byte layout
  `tools/check_clock_elf.py` verifies); the SD driver (597 lines) under FatFs; the hardware JPEG and the display compositor path;
  start-up, caches and the boot hand-over (`startup.S`, `runtime.c`). Easy: GPIO, ADC and keys, UART, watchdog, the byte-wise
  display path. Months, for no gain in what the camera can do.
- **(iii) Hybrid: recommended.** (i) as the base, and new drivers written in Rust on top of `apx_spr_read`/`apx_spr_write` and
  the GPIO calls. The sensors and the printer of this board have no C driver yet; they are where Rust's types would help most
  (a printer strobe that cannot stay high, a sensor select that owns the shared I2C pins).

## 4. One application, camera and simulation

- Already true at the image level: the emulator runs the camera's image unmodified, so the Rust program above is the same bytes in
  both. `vpc-core` has no dependencies and is the same code natively and in WebAssembly, and the page runs the images too.
- As a host back end (the application compiled for the PC or wasm and linked with the simulator): `vpc-core`'s interface is a
  machine (`Emu::enter`, `step_slice`, `render_rgba`, `Keys`, the `Host` trait), with the peripherals modelled at register level
  behind the CPU's `l.mfspr`/`l.mtspr`. To reuse those models without the CPU, the SDK would need its register access behind a
  trait and `vpc-core` would need to expose its register read/write as a public API. That only pays off for a native Rust SDK
  (ii), and the C drivers under a bindings SDK cannot be redirected this way.
- With the recommended shape the practical split is higher up: application code written against traits (`DrawTarget`,
  a key-event source, a clock), a camera implementation over the `-sys` crate, and a small host implementation (a window or a wasm
  canvas) that does not involve the emulator. The emulator stays the test of the real image. Assessment only; nothing built.

## 5. Panics, debugging, stack, size

- **Panic handler**: run. The example's handler formats `PanicInfo` to the SDK's stdout, which goes to the USB log ring
  (`apxd.py logs`) and the UART, paints a red band, then keeps polling the debug link so the host can still read memory or send the
  image back to the loader. Output in the emulator: `RUST PANIC: panicked at src/lib.rs:408:13:` / `index out of bounds: the len
  is 4 but the index is 244`. `panic = "abort"` only; unwinding was not tried and is not wanted here.
- **Faults** (illegal instruction, alignment): the SDK's `exception.c` already reports them on the UART; unchanged by Rust. OpenRISC
  traps on unaligned access, and rustc knows the alignments from the target file (`i64:32`, checked against C by the example and
  by bindgen's assertions).
- **Debug info**: the ELF carries DWARF from GCC (`debug = true`); no debugger was tried. There is no JTAG path known for this
  camera, so in practice debugging is the log, the emulator (`--trace`, `-vv`) and the disassembly, as for C.
- **Stack**: 16 KiB in the linker script, as in the C images. Rust's formatting code is known to be stack-hungry; the example ran
  its formatting and a panic within it, but the high-water mark was not measured. To do: fill the stack with a pattern in the
  emulator and read it back.
- **Size** (final example, loaded bytes per component from the linker map): 179 KB in all. C SDK with TinyUSB 43 KB, picolibc
  7 KB; `core` 50 KB (formatting, including floating point), embedded-graphics 31 KB, the program 29 KB, compiler_builtins 14 KB
  (soft float, 64-bit division), `alloc` 4 KB. So Rust adds about 128 KB, in a 4 MiB RAM where DOOM keeps a 1.5 MiB data buffer:
  no constraint. Against the 2 MiB flash it is 9 %; nothing was written to or built for the flash. Before embedded-graphics was
  added the whole image was 135 KB (run).
- **Speed**: not measured. The code is `-Os` GCC output with library calls for every multiply, as in the C SDK.
