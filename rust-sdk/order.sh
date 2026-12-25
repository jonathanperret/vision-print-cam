#!/bin/bash
# Chooses again which functions of a program run from on-chip RAM (PROGRAM/code-inside.ld) and the order of the others
# (PROGRAM/code-order.ld), for few code cache misses: builds it without either, records in the emulator the code lines its scenes
# (PROGRAM/order-scenes) go through, searches. To be done when what a frame does has changed a lot; without it the program works, only slower.
#      (cd ../emu && cargo build --release) && ./order.sh drive|windup [SECONDS] && (cd .. && cargo vpc build drive|windup)
# On-chip RAM: 0x3500 to 0x4cff. Above it are the BootROM's stack and variables, for the way back to the loader (jt5295/src/end.rs).
set -eu
cd "$(dirname "$0")/$1"
mkdir -p emu-out
BIN=../../emu/target/release
cat > code-inside.ld <<'E'
SECTIONS { .internal : { __internal_start = .; __internal_end = .; } } INSERT AFTER .rodata;
__internal_source = 0;
E
echo ".text : { *(.text.entry) }" > code-order.ld
(cd ../.. && LC_ALL=C cargo vpc build $1) > emu-out/order.log 2>&1 || { tail -20 emu-out/order.log; exit 1; }
traces=()
while read -r name from arguments; do
    case $name in ''|'#'*) continue;; esac
    to=$(echo "$from + 0.2" | bc)
    $BIN/vpcemu build/$1.elf --timer3 --adc1 812 --paper-sensor present $arguments --seconds $to --code-trace $from:$to:emu-out/$name.trace > emu-out/$name.txt 2>&1 < /dev/null &
    traces+=(emu-out/$name.trace)
done < order-scenes
wait
$BIN/code-order --map build/$1.map --part 200000:1200000 --seconds "${2:-40}" --inside "${INSIDE:-3500:6144}" --out code-order.ld "${traces[@]}"
