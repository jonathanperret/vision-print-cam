#!/bin/bash
# Generates apx-sys/src/{flash,card,camera,printer}.rs, the raw declarations behind apx-sys's features of the same names, with bindgen
# (bindgen-cli 0.73.2, libclang 18; the i386 layout trick is explained in bindgen.sh). Run it after changing one of the headers read here.
#   cargo install bindgen-cli && rust-sdk/bindgen-devices.sh        # BINDGEN=path/to/bindgen if it is not in PATH
#
# What is left out is left out on purpose:
#   flash    the functions that erase or program, and the USB command that reaches them (apx_spi_command)
#   card     formatting (apx_storage_format, f_mkfs) and the USB storage command; f_getfree and f_setlabel, which write to the card
#            for a question or a name
# Sources: the standalone SDK (appotech-sdk) for the flash and the card; photo-print's C files, which ran on the camera, for the rest.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
REPO=$(dirname "$HERE")
SDK=$REPO/appotech-sdk
P5=$REPO/c-programs/photo-print
PREFIX=${PREFIX:-$SDK/toolchain/install}
BINDGEN=${BINDGEN:-bindgen}
OUT=$HERE/apx-sys/src
gen() {   # output name, include line(s), then bindgen options
    local out=$OUT/$1.rs w; w=$(mktemp --suffix=.h); shift
    printf "$1" > "$w"; shift
    "$BINDGEN" "$w" --use-core --ctypes-prefix core::ffi --no-doc-comments "$@" \
        -- --target=i386-unknown-none -ffreestanding -I"$SDK/include" -I"$SDK/boards/vision-211646" -I"$SDK/third_party/fatfs" -I"$P5" \
        -isystem "$PREFIX/or1k-appotech-elf/usr/include" -isystem "$PREFIX/or1k-appotech-elf/include" > "$out"
    rm -f "$w"
}
gen flash '#include <appotech/spi.h>\n' \
    --allowlist-function 'apx_spi_(init|read|status|get_info|shutdown)' --allowlist-type 'apx_spi_(info|error)' \
    --allowlist-var 'APX_SPI_(CAPACITY|JEDEC|FLASH_BYTES|SECTOR)'
gen card '#include <appotech/storage.h>\n#include <appotech/sd.h>\n' \
    --allowlist-function 'apx_storage_(mount|sync|unmount)|apx_sd_(get_info|sync)' \
    --allowlist-function 'f_(open|close|read|write|lseek|truncate|sync|opendir|closedir|readdir|mkdir|unlink|rename|stat)' \
    --allowlist-type 'FIL|FILINFO|DIR|FRESULT|apx_sd_info' --allowlist-var '(FA|AM)_.*'
gen camera '#include "sensor_stock.h"\n#include "capture_stock.h"\n#include "photo.h"\n' \
    --allowlist-function '(stk|cap|photo)_.*' --allowlist-type 'stk_.*' --allowlist-var '(STK|CAP|PHOTO)_.*|(stk|cap)_.*'
gen printer '#include "printer_stock.h"\n' \
    --allowlist-function 'pst_.*' --allowlist-type 'pst_.*' --allowlist-var 'PST_.*|pst_.*'
