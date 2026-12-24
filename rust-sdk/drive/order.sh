#!/bin/bash
# Chooses again which functions run from on-chip RAM (code-inside.ld) and the order of the others (code-order.ld), for few code cache
# misses: builds the game without either, records in the emulator the code lines three scenes go through, searches. To be done when
# drawing or driving have changed a lot; without it the game works, only slower.
#      (cd ../../emu && cargo build --release) && ./order.sh [SECONDS] && make
set -eu
cd "$(dirname "$0")"
mkdir -p emu-out
BIN=../../emu/target/release
cat > code-inside.ld <<'E'
SECTIONS { .internal : { __internal_start = .; __internal_end = .; } } INSERT AFTER .rodata;
__internal_source = 0;
E
echo ".text : { *(.text.entry) }" > code-order.ld
rm -f build/drive.elf build/drive-linked.elf
LC_ALL=C make > emu-out/order.log 2>&1 || { tail -20 emu-out/order.log; exit 1; }
scene() { n=$1; shift; $BIN/vpcemu build/drive.elf --timer3 --adc1 812 --paper-sensor present --key 3:SHUTTER:0.15 --key 3.6:SHUTTER:0.15 "$@" \
    --seconds 9.3 --code-trace 9.1:9.3:emu-out/$n.trace > /dev/null 2>&1; }
scene ahead --key 5:UP:0.2 & scene view --key 5:UP:0.2 --key 5.5:PRINT:0.15 & scene back --key 4.5:DOWN:7 & wait
$BIN/code-order --map build/drive.map --part 200000:1200000 --seconds "${1:-40}" --inside "${INSIDE:-3500:6912}" --out code-order.ld emu-out/{ahead,view,back}.trace
