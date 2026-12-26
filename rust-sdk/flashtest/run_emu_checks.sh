#!/bin/bash
# The flash write test in the emulator: a pass, and that its writing code refuses every place outside its 4 KB. No more, as the experiment is
# done and the installer has writing code of its own, tested in ../flashwrite. Host only: no USB, no camera; the emulator writes a copy of
# the flash in memory.
set -euo pipefail
cd "$(dirname "$0")/../.."
OUT=rust-sdk/flashtest/emu-out
DUMP=dumps/stock-flash.bin
rm -rf $OUT; mkdir -p $OUT
# Cargo keeps both builds but the program file is made only when it links: touch to link again
(touch rust-sdk/flashtest/src/main.rs && cd rust-sdk/flashtest && cargo build --features refusals) > $OUT/build-refusals.txt 2>&1 || { cat $OUT/build-refusals.txt; exit 1; }
cp rust-sdk/flashtest/build/flashtest.elf $OUT/refusals.elf
touch rust-sdk/flashtest/src/main.rs; tools/vpc/target/release/vpc build flashtest > $OUT/build.txt 2>&1 || { cat $OUT/build.txt; exit 1; }

run() {         # NAME PROGRAM SECONDS [options]: log in NAME.log, the flash in NAME.bin if anything wrote to it
    local name=$1 elf=$2 seconds=$3; shift 3
    emu/target/release/vpcemu $elf --sram-noise --allow-flash-writes --flash $DUMP --flash-out $OUT/$name.bin --seconds $seconds "$@" > $OUT/$name.log 2>&1 || true
}
# the flash has been summed by 6 s: a block read takes its time in the emulator
run pass rust-sdk/flashtest/build/flashtest.elf 16 --key 6:SHUTTER:0.2 &
run refusals $OUT/refusals.elf 9 &
wait
says() { if grep -aq -- "$2" $OUT/$1.log; then echo "ok $1: $2"; else echo "PROBLEM: $1: no '$2'"; fi; }
same() { if [ ! -f $OUT/$1.bin ] || cmp -s $OUT/$1.bin $DUMP; then echo "ok $1: the flash is as before"; else echo "PROBLEM: $1: the flash has changed"; fi; }

says pass 'SPI flash sector 1ff000 erased'      # that it did write is seen in the log only
says pass '16 pages written: wrong bits 0, unstable 0'
says pass 'PASS: sector blank again, rest unchanged'
same pass

refused=$(grep -ac 'FT refusal: .*: Err(Place)' $OUT/refusals.log || true)
asked=$(grep -ac 'FT refusal:' $OUT/refusals.log || true)
if [ "$refused" = 14 ] && [ "$asked" = 14 ] && ! grep -aq 'SPI flash sector' $OUT/refusals.log; then echo "ok refusals"; else echo "PROBLEM: refusals: $refused of $asked"; fi
same refusals
rm -f $OUT/*.bin
