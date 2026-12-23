#!/bin/bash
# The equivalence check: the scripted session of tools/session.sh in the native build and in the wasm build under
# node, compared with tools/doom-session.ref and with each other.
#   tools/check-equivalence.sh OUTDIR
# tools/doom-session.ref was recorded on 2026-12-21 from the C emulator (emu/, now retired and removed; it is in the Git
# history), built headless with a patch that printed the same [trace] lines as `vpcemu-rs --trace`: sha256 of the pixels of
# each screenshot, of the WAV, and the normalised stderr (UART console with emulated timestamps, emulator log, trace lines with
# cycle count, PC and hashes of picture, RAM and registers). Re-record it only on purpose: tools/compare.py --record DIR.
# Re-recorded on 2026-12-23 from vpcemu-rs, when the DOOM image moved to the shared SDK: with the old image the emulator still matched
# the C emulator's recording exactly; with the new one the pictures and the sound are unchanged, sizes, cycle counts and hashes are not.
# Again the same day for the DOOM image that can unpack its own data: pictures and sound unchanged.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"; cd "$here/.."
out="$1"
cargo build --release -p vpcemu-rs
./build-web.sh
echo "== Rust, native"; "$here/run-session.sh" "$out/rs" target/release/vpcemu-rs --trace
echo "== Rust, wasm under node"; node "$here/node-run.mjs" > "$out/wasm.txt" 2> "$out/wasm-stderr.txt"; tail -n 1 "$out/wasm.txt"
status=0
echo "== native Rust against the C emulator's recorded session"; python3 "$here/compare.py" "$here/doom-session.ref" "$out/rs" || status=1
echo "== native Rust against wasm (cycle count, PC, picture, RAM and register hashes at each screenshot time)"
if diff <(grep '^\[trace' "$out/rs/stderr.txt") <(grep '^\[trace' "$out/wasm.txt" | sed '$d'); then
    echo "RESULT: $(grep -c '^\[trace' "$out/rs/stderr.txt") trace lines identical"
else echo "RESULT: TRACES DIFFER"; status=1; fi
exit $status
