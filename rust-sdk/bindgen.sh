#!/bin/bash
# Generates Rust declarations for the C SDK with bindgen, into apx-sys/src/bindings.rs (tried on 2026-12-20 with bindgen-cli 0.73.2 and libclang 18: 104 functions,
# and its 83 size/offset assertions compile for the camera target). clang has no OpenRISC target, so the headers are read as
# i386: 32-bit, little endian, 64-bit integers and doubles aligned to 4, as GCC lays them out for or1k. `static inline` functions
# (apx_spr_read, apx_mmio_*, apx_deadline_expired) are not generated: write those in Rust.
#   cargo install bindgen-cli && rust-sdk/bindgen.sh > bindings.rs
set -euo pipefail
REPO=$(cd "$(dirname "$0")/.." && pwd)
SDK=$REPO/Action_Digital_Kids_Camera_DOOM/firmware/sdk
PREFIX=${PREFIX:-$REPO/appotech-sdk/toolchain/install}
W=$(mktemp --suffix=.h)
for h in soc uart display buttons debug usb gpio adc power sd audio jpeg; do echo "#include <appotech/$h.h>"; done > "$W"
bindgen "$W" --use-core --ctypes-prefix core::ffi --allowlist-function 'apx_.*' --allowlist-type 'apx_.*' --allowlist-var 'APX_.*' \
    -- --target=i386-unknown-none -ffreestanding -I"$SDK/include" -I"$SDK/boards/vision-211646" -isystem "$PREFIX/or1k-appotech-elf/usr/include"
rm -f "$W"
