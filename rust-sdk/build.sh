#!/bin/bash
# Rust for the Vision Print Camera 211646 (AppoTech JT5295): everything from an empty Linux machine to a Rust image running in
# the emulator. These are the commands of the study of 2026-12-20 (REPORT.md), put in order. The script as a whole has NOT been
# re-run from a clean machine: each step was run by hand, once, in this order. About 1.5 hours on 4 cores, 12 GB of disk.
#
#   rust-sdk/build.sh            all steps
#   rust-sdk/build.sh example    only the last two (rebuild and run the example)
#
# Ubuntu 24.04 packages: build-essential git python3 flex bison texinfo meson ninja-build libgmp-dev libmpfr-dev libmpc-dev
# libisl-dev, pip package pyelftools, and rustup. Nothing here talks to USB or to a camera.
set -euo pipefail
REPO=$(cd "$(dirname "$0")/.." && pwd)
WORK=${WORK:-$HOME/rust-jt5295}           # compiler sources and builds, outside the repository
SDKC=$REPO/appotech-sdk                   # the standalone C SDK: toolchain recipe and patches
PREFIX=$SDKC/toolchain/install            # or1k-appotech-elf C toolchain
JIT=$WORK/gcc-install                     # the cross libgccjit
CG=$WORK/rustc_codegen_gcc
CG_COMMIT=43c8b8dc57b474a066cad0e720065d67acd6d334          # rust-lang/rustc_codegen_gcc, 2026-12-20
mkdir -p "$WORK"

fetch() {   # directory, repository, commit, branch name: a shallow checkout of one commit
    [ -d "$1/.git" ] && return
    mkdir -p "$1" && git -C "$1" init -q && git -C "$1" fetch -q --depth=1 "https://github.com/$2" "$3"
    git -C "$1" checkout -q -b "$4" FETCH_HEAD
}

if [ "${1:-all}" = all ]; then
# 1. Submodules. picolibc is a submodule of appotech-sdk: without it, toolchain/build.py finds an empty folder and fails.
git -C "$REPO" submodule update --init
git -C "$SDKC" submodule update --init third_party/tinyusb third_party/picolibc

# 2. The C toolchain, by the upstream recipe (appotech-sdk/README.md). The builder insists on these branch names.
#    gnutools/binutils-gdb is the mirror the README names.
fetch "$WORK/compilers/gcc" gcc-mirror/gcc 71b50793e1e2b12b36baff23c1211e43b8c86ecd gcc16-openrisc-appotech
fetch "$WORK/compilers/binutils-gdb" gnutools/binutils-gdb 6ce87bbc521cf46eaee9a1f7ef61cee2cdfb3e32 binutils-openrisc-appotech
export APPOTECH_COMPILERS=$WORK/compilers
for stage in binutils gcc picolibc libgcc; do python3 "$SDKC/toolchain/build.py" $stage; done

# 3. A cross libgccjit: the GCC fork that rustc_codegen_gcc requires (its libgccjit.version), plus the AppoTech patch (applies
#    as it is) and one more (no l.msync for atomics). Only the compiler proper is built; libgcc comes from step 2.
git clone -q https://github.com/rust-lang/rustc_codegen_gcc "$CG" && git -C "$CG" checkout -q $CG_COMMIT
fetch "$WORK/gcc-rust" rust-lang/gcc "$(cat "$CG/libgccjit.version")" jit-appotech        # eb98108f, GCC 17.0.0 20261202
git -C "$WORK/gcc-rust" apply "$SDKC/toolchain/patches/gcc-jt5295.patch"
git -C "$WORK/gcc-rust" apply "$REPO/rust-sdk/patches/gcc-or1k-appotech-no-msync.patch"
mkdir -p "$WORK/gcc-rust-build" && cd "$WORK/gcc-rust-build"
"$WORK/gcc-rust/configure" --target=or1k-appotech-elf --prefix="$JIT" --enable-languages=jit --enable-host-shared \
    --enable-checking=release --disable-bootstrap --disable-multilib --disable-nls --disable-werror --without-headers \
    --disable-shared --disable-threads --disable-libssp --disable-libquadmath --disable-libgomp --disable-libatomic \
    --with-as="$PREFIX/bin/or1k-appotech-elf-as" --with-ld="$PREFIX/bin/or1k-appotech-elf-ld"
make -j"$(nproc)" all-gcc && make install-gcc

# 4. rustc_codegen_gcc with two fixes (patches/rustc_codegen_gcc.patch), built with the nightly it pins (rustup installs it).
cd "$CG" && git apply "$REPO/rust-sdk/patches/rustc_codegen_gcc.patch"
echo "gcc-path = \"$JIT/lib\"" > config.toml
./y.sh prepare --cross        # only needed for its own sysroot build; it also installs the pinned nightly
./y.sh build --release

# 5. The emulator.
cargo build --release --manifest-path "$REPO/emu-rs/Cargo.toml" -p vpcemu-rs
fi

# 6. The example: C SDK library, Rust static library (core and alloc from source), link, manifest.
make -C "$REPO/rust-sdk/example" RUST_GCC="$CG" GCCJIT="$JIT/lib/libgccjit.so" PREFIX="$PREFIX"

# 7. Run it: 6 emulated seconds, SHUTTER at 3 s (the program panics on purpose), two screenshots, the UART on stderr.
mkdir -p "$REPO/rust-sdk/example/build/emu"
"$REPO/emu-rs/target/release/vpcemu-rs" doom --manifest "$REPO/rust-sdk/example/build/hello-rust.manifest.json" --no-wad \
    --seconds 6 --shot 2.5:"$REPO/rust-sdk/example/build/emu/hello.png" --key 3:SHUTTER:0.3 \
    --shot 5.5:"$REPO/rust-sdk/example/build/emu/hello-panic.png" --scale 2 2>&1 | tee "$REPO/rust-sdk/example/build/emu/hello-emu.log"
