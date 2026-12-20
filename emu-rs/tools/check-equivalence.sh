#!/bin/bash
# The equivalence check: the scripted session of tools/session.sh in the C emulator, in the native Rust build and
# in the wasm build under node, then the comparisons.
#   tools/check-equivalence.sh C_VPCEMU OUTDIR
# C_VPCEMU: a built vpcemu of ../emu. To compare cycle counts, PC and RAM hashes too, build a copy of ../emu with
# tools/c-trace.patch applied and set VPC_TRACE=1. The C program finds the project from its own path, so a copy
# built elsewhere needs links named dumps and Action_Digital_Kids_Camera_DOOM next to its folder.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"; cd "$here/.."
c="$1"; out="$2"
cargo build --release -p vpcemu-rs
./build-web.sh
echo "== C emulator"; "$here/run-session.sh" "$out/c" "$c"
echo "== Rust, native"; "$here/run-session.sh" "$out/rs" target/release/vpcemu-rs --trace
echo "== Rust, wasm under node"; node "$here/node-run.mjs" > "$out/wasm.txt" 2> "$out/wasm-stderr.txt"; tail -n 1 "$out/wasm.txt"
status=0
echo "== C against native Rust"; python3 "$here/compare.py" "$out/c" "$out/rs" || status=1
echo "== native Rust against wasm (cycle count, PC, picture, RAM and register hashes at each screenshot time)"
if diff <(grep '^\[trace' "$out/rs/stderr.txt") <(grep '^\[trace' "$out/wasm.txt" | sed '$d'); then
    echo "RESULT: $(grep -c '^\[trace' "$out/rs/stderr.txt") trace lines identical"
else echo "RESULT: TRACES DIFFER"; status=1; fi
exit $status
