#!/bin/bash
# Builds a program without any C:  rust-sdk/jt5295/build.sh FOLDER   ->  FOLDER/build/NAME.elf (and NAME-linked.elf, NAME.disasm)
# FOLDER has a Cargo.toml with a staticlib whose `main` jt5295 calls.
set -eu
cd "$1"; here=$PWD; sdk=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." 2>/dev/null && pwd || true)
root=$(git rev-parse --show-toplevel); sdk=$root/rust-sdk; tc=$sdk/toolchain
bin=$(dirname "$(readlink "$tc/gcc-install/or1k-appotech-elf/bin/ld" || echo "$tc/bin/ld")")
name=$(sed -n 's/^name *= *"\(.*\)"/\1/p' Cargo.toml | head -1); ext=so; [ "$(uname -s)" = Darwin ] && ext=dylib
export CG_GCCJIT_LIBRARY_PATH=$tc/gcc-install/lib/libgccjit.$ext PATH="$tc/gcc-install/bin:$bin:$PATH"
export RUSTFLAGS="-Zcodegen-backend=$tc/rustc_codegen_gcc/target/release/librustc_codegen_gcc.$ext -Cpanic=abort -Cllvm-args=-mappotech -Cllvm-args=-fno-delayed-branch -Cllvm-args=-fno-pic"
cargo +nightly-2026-12-20 build --release --target "$sdk/or1k-appotech-none.json" --target-dir target ${CARGO_ARGS:-} \
    -Zbuild-std=core,alloc,compiler_builtins -Zbuild-std-features=compiler-builtins-mem -Zjson-target-spec
mkdir -p build
"$bin/or1k-appotech-elf-ld" -EL -T"$sdk/apx/apx.ld" --no-warn-rwx-segments --gc-sections --build-id=none -Map "build/$name.map" -o "build/$name-linked.elf" \
    "target/or1k-appotech-none/release/lib${name//-/_}.a"
"$bin/or1k-appotech-elf-objdump" -d "build/$name-linked.elf" > "build/$name.disasm"
"$bin/or1k-appotech-elf-size" "build/$name-linked.elf"
"${PYTHON:-python3}" "$root/tools/program_file.py" pack "build/$name-linked.elf" "build/$name.elf" --build-id "$(shasum -a 256 "build/$name-linked.elf" | cut -c1-16)"
