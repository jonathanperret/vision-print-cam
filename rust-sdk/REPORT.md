# Rust SDK for the JT5295 print camera: feasibility report

2026-12-20. Done in a cloud Linux machine; no camera involved. Details, sources and every obstacle: [NOTES.md](NOTES.md).

## Verdict

**Feasible now, with a nightly toolchain and three small patches.** A `no_std` Rust program with `core`, `alloc` and an
unmodified crates.io crate (embedded-graphics) was compiled for this CPU, linked with the C SDK for board vision-211646, and run
in `emu-rs`. It has not run on the camera.

## Route

rustc with **rustc_codegen_gcc**, using a **cross libgccjit built from rust-lang's GCC fork plus the AppoTech patch**.

- rustc_codegen_gcc requires its own GCC fork (<https://github.com/rust-lang/rustc_codegen_gcc>, commit `43c8b8dc` of 2026-12-20;
  fork <https://github.com/rust-lang/gcc> at `eb98108f`, GCC 17.0.0). `gcc-jt5295.patch` applies to it unchanged.
- LLVM: no OpenRISC back end upstream (LLVM 24 `main`, <https://github.com/llvm/llvm-project/blob/main/llvm/CMakeLists.txt>); the
  out-of-tree one (<https://github.com/openrisc/llvm-or1k>) stopped in April 2018. Not realistic.
- gccrs cannot compile `core` yet (reports to August 2026, <https://gcc.gnu.org/pipermail/gcc/2026-September/248892.html>). It will
  be the simplest route when it can: it is already in the patched GCC tree.
- mrustc (Rust to C) targets bootstrapping rustc on x86-64 (<https://github.com/thepowersgang/mrustc>). Not tried.

## What was built and run

`example/`: Rust static library exporting `main`, linked with the SDK's `startup.o`, `libappotech.a` and a copy of sensorid's
linker script; ELF and manifest in the DOOM build's format. UART output from the emulator (`shots/hello-emu.log`):

```
HELLO-RUST: main (rustc 1.103.0-nightly via rustc_codegen_gcc)
HELLO-RUST: display ready 320x240
HELLO-RUST: checks passed (mask 0x0); 17 primes, top 59, pi 3.14
HELLO-RUST: C calling convention mask 0x0 (0 = all ten cases agree)
HELLO-RUST: frame 1 sent
HELLO-RUST: idle; SHUTTER panics on purpose
RUST PANIC: panicked at src/lib.rs:408:13:
index out of bounds: the len is 4 but the index is 244
```

`shots/hello.png`: eight colour bars on top; four text lines drawn by Rust with the 5x7 font ("HELLO FROM RUST" in orange,
"NO-STD ON THE JT5295", "17 PRIMES, TOP 59, PI 3.14", "CHECKS PASSED  FFI 0X0" in green); below, on dark red rings, shapes drawn
by embedded-graphics: an orange ring, a green triangle, a fan of lines, a white rounded frame and its own yellow text.
`shots/hello-panic.png`: the same with a red band on top, after the emulated SHUTTER press.

The checks cover 32- and 64-bit multiply/divide, soft float, structure layout, `Vec`/`String`/formatting, and ten C
calling-convention cases in both directions. In the final ELF the Rust half uses only base instructions and every branch is
followed by `l.nop`.

## What had to be changed

1. **rustc has no or1k architecture** and refuses `extern "C"` for an unknown one. The target file names `sparc`, whose rules for
   C calls (structures by pointer, scalars direct) are the same as GCC's or1k rules; verified by the ten cases. Side effects:
   `cfg(target_arch)` is wrong, and rustc cannot link a `[[bin]]` itself, hence the static library.
2. **rustc_codegen_gcc** (`patches/rustc_codegen_gcc.patch`, two small fixes): `-m` options must reach the driver (objects were big
   endian), and variadic calls must not count their extra arguments as parameters (they went into registers; or1k wants the stack).
3. **GCC** (`patches/gcc-or1k-appotech-no-msync.patch`, libgccjit only): no `l.msync` for atomics under `-mappotech`; the emulator
   rejects that instruction and the chip is unknown.
4. Rust code placed in the 768 KB bank (the 128 KB runtime window was 40 KB short).
5. Build recipe: picolibc is a submodule that must be initialised; `sourceware.org` was unreachable, GitHub mirrors used.

## Recipe

`rust-sdk/build.sh` holds every command in order (toolchain, libgccjit, back end, example, emulator run). It was assembled from
the commands run by hand; the script as a whole has not been re-run from a clean machine. The parts specific to Rust are below.

## Using the macOS toolchain built by the workflow

`.github/workflows/rust-toolchain-macos.yml` (run on GitHub's macOS arm64 runners) builds the toolchain. Run with `-f release=true`
it builds every compiler from source and publishes a GitHub release; the first is
[toolchain-20261221-c2d557d](https://github.com/jonathanperret/vision-print-cam/releases/tag/toolchain-20261221-c2d557d)
(2026-12-21, run 50797862132), which anyone can download, with the licence texts inside the archives and the release notes saying
where the corresponding source is (the owner's forks of gcc, binutils-gdb, picolibc and rustc_codegen_gcc, where tags keep the
pinned commits, and our patches at the release tag). Run artifacts expire after 90 days; the release does not. Both hold `rust-jt5295-macos-arm64.tar.gz` (the cross libgccjit with its GCC 17 driver, 158 MB unpacked,
and `librustc_codegen_gcc.dylib`) and `or1k-appotech-elf-macos-arm64.tar.gz` (the C toolchain, which a local
`tools/build-toolchain.sh` also gives). Set up on the owner's Mac on 2026-12-21 from run 50691056771, and the example built and
ran in `emu-rs` (picture as in the screenshots; bytes differ from the committed build only in a few places, build id and paths):

```
gh release download toolchain-20261221-c2d557d -R jonathanperret/vision-print-cam -D DIR   # or: gh run download RUN -n toolchain-macos-arm64 -D DIR
brew install gmp mpfr libmpc isl zstd   # the compilers link these dynamically
T=rust-sdk/toolchain          # ignored by Git; the Makefiles look here by default
mkdir -p $T && tar -C $T -xzf DIR/rust-jt5295-macos-arm64.tar.gz
mv $T/pkg/rustc_codegen_gcc $T/ && rmdir $T/pkg
# libgccjit was configured on the runner with absolute paths to its assembler and linker; give it ours in its tool folder
mkdir -p $T/gcc-install/or1k-appotech-elf/bin
ln -sf $PWD/appotech-sdk/toolchain/install/bin/or1k-appotech-elf-as $T/gcc-install/or1k-appotech-elf/bin/as
ln -sf $PWD/appotech-sdk/toolchain/install/bin/or1k-appotech-elf-ld $T/gcc-install/or1k-appotech-elf/bin/ld
rustup toolchain install nightly-2026-12-20 --component rust-src,rustc-dev,llvm-tools-preview   # the channel in rust-toolchain.toml
make -C rust-sdk/example      # or rust-sdk/demo
```

The Makefiles put `gcc-install/bin` first on PATH, because libgccjit calls its GCC 17 driver by name; without it the build fails with "error invoking gcc driver"; without the two links, the driver runs the Mac's own
assembler ("clang: error: unknown argument: '--traditional-format'").

## Second example: vpc-demo

[demo/](demo/README.md) is a larger program built the same way: a menu and five screens (a fire effect, integer 3D wireframes over
a starfield, a small shooting game with sound, a key tester, an information screen), 2,400 lines of Rust. It uses the recommended
SDK shape: [apx-sys](apx-sys) is bindgen's output for the SDK headers, [apx](apx) a safe layer (board, keys, an indexed frame that
embedded-graphics draws on, palette-to-NV21 conversion with two plane sets, a four-voice synthesiser on the SDK's audio stream,
console, heap, panic screen), and the program calls only `apx`.

In `emu-rs` (`demo/run-emu.sh`): every screen at 30 frames per second, 6.4 ms per frame for the colour conversion, sound streamed
for 40 s without an underrun, the heap back to 128 bytes after each screen, the deliberate panic shown on screen, and POWER held
3 s ending in the power-off sequence. Image: 220 KB loaded, 164 KB of it Rust. Screenshots in `shots/demo/`. Later launched on the camera (2026-12-21, see `demo/README.md`); owner: "worked great".

## The camera's own devices

[devices/](devices/README.md) (2026-12-23, **emulator only so far**) adds the image sensors, the printer, the memory card and the flash
(read only) to `apx`, each behind a feature, with an example program that uses all four and contains no `unsafe` beyond its exported
entry point. The raw declarations come from [bindgen-devices.sh](bindgen-devices.sh).

Also on 2026-12-23: `apx::ladder` and `apx::multikeys` read several keys held together from the one ladder value, and [keymeasure/](keymeasure/README.md)
measured on the camera what it really reads then: each key has its own resistor ([re/keys/README.md](../re/keys/README.md)).

## Installed size of the toolchain

Measured on 2026-12-20 with `du -sh` in the cloud machine (x86-64 Linux), build directories not counted.

| Piece | As installed | Needed to build an image | Needed only to build the toolchain |
|---|---|---|---|
| C toolchain, `appotech-sdk/toolchain/install` | 1.5G | all of it: 1.5G (167M once stripped) | - |
| Cross libgccjit prefix | 1.7G | `lib/libgccjit.so` alone: 394M (29M stripped) | the rest (`bin` 457M, `libexec` 819M, `share`, `include`): a second copy of the compiler programs |
| rustc_codegen_gcc | checkout 279M | `librustc_codegen_gcc.so`: 5.1M, nothing else from the checkout | the checkout and its `target/` (107M) |
| Rust nightly-2026-12-20 under `~/.rustup` | 1.5G with rust-src, rustc-dev, llvm-tools | 673M: the minimal profile plus rust-src (87M of it) | rustc-dev, to compile the back end; llvm-tools is not used by anything here |
| cargo's cache, `~/.cargo/registry` | 176M | 34M: 21 crates for `-Zbuild-std` and embedded-graphics | the other 142M: crates for the back end, bindgen and hyperfine |
| **Total** | **5.2G** | **2.6G** as built, **0.9G** with both compilers stripped | |

- "Needed to build an image" was tested, not deduced: with the libgccjit prefix and the rustc_codegen_gcc checkout renamed out of
  the way, a fresh `RUSTUP_HOME` (minimal profile + rust-src) and a fresh `CARGO_HOME`, `make` built the example from nothing and
  the image gave the same nine UART lines in the emulator. `rustc-dev` and `llvm-tools` can be dropped from an image-building
  machine; `rust-src` cannot (`core` and `alloc` are compiled from it).
- libgccjit calls the C toolchain's assembler by the absolute path given at configure time (`--with-as`), so the C toolchain
  must stay where it was when libgccjit was built.
- The compilers are installed with debug information. Stripped copies (`strip` on every host executable of a copy of the C
  toolchain, and on a copy of `libgccjit.so`) built the same image: `segment3`, which holds all the Rust code, is byte-identical.
- The machine's rustup also holds a stable toolchain (`~/.rustup` is 2.1G in all); it is not used.
- For comparison, what can be deleted after the build: GCC and binutils sources 2.1G, the GCC fork's source 1.5G, the C toolchain's
  build directory 2.8G, libgccjit's 3.1G.

Commands:

```sh
du -sh appotech-sdk/toolchain/install $JIT $JIT/lib/libgccjit.so.0.0.1 $CG $CG/target $CG/target/release/librustc_codegen_gcc.so
du -sh ~/.rustup/toolchains/nightly-2026-12-20-x86_64-unknown-linux-gnu ~/.cargo/registry
rustup +nightly-2026-12-20 component list --installed
# the minimal set, in a separate place
export RUSTUP_HOME=$M/rustup CARGO_HOME=$M/cargo CARGO_TARGET_DIR=$M/target
rustup toolchain install nightly-2026-12-20 --profile minimal -c rust-src
cp $JIT/lib/libgccjit.so.0.0.1 $M/jit/libgccjit.so; cp $CG/target/release/librustc_codegen_gcc.so $M/backend/
mv $JIT $JIT.hidden; mv $CG $CG.hidden          # put back afterwards
make -C rust-sdk/example BUILD=$M/build RUST_LIB=$M/target/or1k-appotech-none/release/libhello_rust.a \
    TOOLCHAIN=nightly-2026-12-20 BACKEND=$M/backend/librustc_codegen_gcc.so GCCJIT=$M/jit/libgccjit.so
du -sh $M/rustup $M/cargo $M/jit $M/backend
# stripped copies
cp -a appotech-sdk/toolchain/install $M/ctool
find $M/ctool -type f \( -perm -u+x -o -name "*.so*" \) -exec sh -c 'file "$1" | grep -q "ELF 64-bit.*x86-64" && strip "$1"' _ {} \;
strip -o $M/jit/libgccjit-stripped.so $M/jit/libgccjit.so
make -C rust-sdk/example ... PREFIX=$M/ctool GCCJIT=$M/jit/libgccjit-stripped.so
```

## Remaining steps

- Run the image on the camera (`ramlaunch.py` takes an `.APX` file): minutes, the owner's decision.
- Replace the stand-in by a real `or1k` architecture in rustc (about 40 lines plus a rustc build), or keep the stand-in and the
  ten-case check as a regression test: 1 to 2 days for the former.
- Offer the two rustc_codegen_gcc fixes upstream: half a day. Nothing was sent to anyone.
- Bindings crate and safe wrapper: 3 to 5 days.
- Measure stack use; every nightly bump costs a 25-minute libgccjit rebuild.

## Recommended SDK shape

**Hybrid.** A `-sys` crate generated by bindgen (`bindgen.sh` works: 104 functions, layout assertions pass, clang's i386 as a
layout stand-in) with a safe wrapper (console, `DrawTarget`, keys, GPIO), and new drivers (sensors, printer) written in Rust on
top. Do not rewrite USB (TinyUSB and its 765-line port), FatFs and the SD driver, the hardware JPEG path or the clock switch
(assembly with a verified byte layout). A generated register crate is not possible: the peripherals are special-purpose
registers, not memory, and `soc.h` describes none of them.

## Unverified

Anything on the real camera; whether the chip implements `l.msync` or `l.lwa`/`l.swa` (none is emitted now: compare-and-swap is
switched off in the target file); stack use; speed; unwinding; a debugger; the stand-in beyond the ten cases and bindgen's
assertions; rustc_codegen_gcc's own test suite with the patches; `build.sh` end to end.

## Branch

**Pushed** as branch `rust-sdk-study` of github.com/jonathanperret/vision-print-cam (a first attempt was refused with a 403 until
the session was given write access). Nothing went to `main`.

---

## Appendix: the Rust-specific parts of the recipe

Target file `or1k-appotech-none.json`:

```json
{
  "arch": "sparc",
  "cpu": "generic",
  "crt-objects-fallback": "false",
  "data-layout": "e-m:e-p:32:32-i8:8-i16:16-i64:32-i128:32-f64:32-f128:32-n32-S32",
  "eh-frame-header": false,
  "emit-debug-gdb-scripts": false,
  "linker": "or1k-appotech-elf-gcc",
  "linker-flavor": "gnu-cc",
  "llvm-target": "or1k-appotech-elf",
  "max-atomic-width": 32,
  "atomic-cas": false,
  "no-default-libraries": true,
  "panic-strategy": "abort",
  "relocation-model": "static",
  "singlethread": true,
  "target-endian": "little",
  "target-pointer-width": 32
}
```

Cross libgccjit (`$CG` = rustc_codegen_gcc checkout, `$PREFIX` = the C toolchain, `$JIT` = install prefix):

```sh
git clone https://github.com/rust-lang/gcc gcc-rust && cd gcc-rust && git checkout "$(cat $CG/libgccjit.version)"
git apply appotech-sdk/toolchain/patches/gcc-jt5295.patch rust-sdk/patches/gcc-or1k-appotech-no-msync.patch
mkdir ../gcc-rust-build && cd ../gcc-rust-build
../gcc-rust/configure --target=or1k-appotech-elf --prefix=$JIT --enable-languages=jit --enable-host-shared \
    --enable-checking=release --disable-bootstrap --disable-multilib --disable-nls --disable-werror --without-headers \
    --disable-shared --disable-threads --disable-libssp --disable-libquadmath --disable-libgomp --disable-libatomic \
    --with-as=$PREFIX/bin/or1k-appotech-elf-as --with-ld=$PREFIX/bin/or1k-appotech-elf-ld
make -j4 all-gcc && make install-gcc
```

Back end:

```sh
cd $CG && git apply rust-sdk/patches/rustc_codegen_gcc.patch
echo "gcc-path = \"$JIT/lib\"" > config.toml && ./y.sh prepare --cross && ./y.sh build --release
```

Cargo (there is no `.cargo/config.toml`; `example/Makefile` passes this; `Cargo.toml` has `crate-type = ["staticlib"]`,
`panic = "abort"`, `opt-level = "s"`):

```sh
CG_GCCJIT_LIBRARY_PATH=$JIT/lib/libgccjit.so PATH=$PREFIX/bin:$PATH \
RUSTFLAGS="-Zcodegen-backend=$CG/target/release/librustc_codegen_gcc.so -Cpanic=abort \
  -Cllvm-args=-mappotech -Cllvm-args=-fno-delayed-branch -Cllvm-args=-fno-pic" \
cargo +nightly-2026-12-20 build --release --target ../or1k-appotech-none.json \
  -Zbuild-std=core,alloc,compiler_builtins -Zjson-target-spec
```

Link (sensorid's line with the Rust library added):

```sh
or1k-appotech-elf-gcc $SDK_LTO_CFLAGS -nostartfiles -Thello.ld \
  -Wl,-u,stdout,-u,sbrk,-u,__mulsi3,-u,__udivsi3,-u,__divsi3,-u,__umodsi3,-u,__modsi3 \
  -Wl,-e,_start,--gc-sections,--build-id=none,--defsym=APX_HEAP_SIZE=12288 -o hello-rust.elf \
  startup.o ffi_check.o -Wl,--start-group libhello_rust.a libappotech.a -Wl,--end-group
```

Linker script addition (`example/hello.ld`):

```
 .rust_code : ALIGN(4) { *libhello_rust.a:*(.text .text.*) } > EXTRA_RAM
 .rust_tables : ALIGN(4) { *libhello_rust.a:*(.rodata .rodata.*) } > EXTRA_RAM
```

Patches: [patches/rustc_codegen_gcc.patch](patches/rustc_codegen_gcc.patch),
[patches/gcc-or1k-appotech-no-msync.patch](patches/gcc-or1k-appotech-no-msync.patch).

Run: `emu-rs/target/release/vpcemu-rs doom --manifest rust-sdk/example/build/hello-rust.manifest.json --no-wad --seconds 6
--shot 2.5:hello.png --key 3:SHUTTER:0.3 --shot 5.5:hello-panic.png --scale 2`
