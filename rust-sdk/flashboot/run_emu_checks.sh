#!/bin/bash
# The starter and tools/flash_image.py: whole flash images started from the BootROM, with noise in the RAM. Host only: no USB, no camera,
# nothing writes a flash. Both ways into the starter, with the demo as the program.
set -euo pipefail
cd "$(dirname "$0")/../.."
OUT=rust-sdk/flashboot/emu-out
EMU="emu/target/release/vpcemu --sram-noise"
rm -rf $OUT; mkdir -p $OUT
tools/vpc/target/release/vpc build flashboot > $OUT/build.txt 2>&1 || { cat $OUT/build.txt; exit 1; }
expect() {      # NAME TEXT [emulator options]: its log must have TEXT
    local name=$1 text=$2; shift 2
    $EMU "$@" > $OUT/$name.log 2>&1 || true
    if grep -aq -- "$text" $OUT/$name.log; then echo "ok $name"; else echo "PROBLEM: $name: no '$text'"; fi
}
$EMU --seconds 4.6 --shot 4.5:$OUT/stock.png > $OUT/stock.log 2>&1
for way in jump header; do
    python3 tools/flash_image.py --switch $way build rust-sdk/demo/build/demo.elf $OUT/$way.bin
    python3 tools/flash_image.py verify $OUT/$way.bin rust-sdk/demo/build/demo.elf
    on="--flash $OUT/$way.bin --guard-boot"
    expect $way-starts 'VPC-DEMO: MENU' $on --seconds 2
    expect $way-power 'VPC-DEMO: MENU' $on --seconds 2.5 --key 0:POWER:0.5
    expect $way-back 'BACK held' $on --seconds 1 --key 0:BACK:1
    expect $way-back-power 'BACK held' $on --seconds 1.5 --key 0:POWER:0.5 --key 0.5:BACK:0.5
    # the flash as the writing leaves it: before the switch stock starts, after it and without a program the starter goes to the loader
    rm -rf $OUT/cuts-$way
    python3 tools/flash_image.py cuts $OUT/$way.bin $OUT/cuts-$way
    part=$([ $way = jump ] && echo jump || echo switch)
    last_starter=$(grep -- '-starter-after-' $OUT/cuts-$way/cuts.txt | tail -1)
    switched=$(grep -- "-$part-after-" $OUT/cuts-$way/cuts.txt | tail -1)
    program=$(grep -- '-program-after-erase' $OUT/cuts-$way/cuts.txt | head -1)
    $EMU --flash $OUT/cuts-$way/$last_starter.bin --seconds 4.6 --shot 4.5:$OUT/$way-before.png > $OUT/$way-before.log 2>&1 || true
    cmp -s $OUT/stock.png $OUT/$way-before.png && echo "ok $way-before-the-switch" || echo "PROBLEM: $way: stock does not start before the switch"
    expect $way-switched 'to the USB loader' --flash $OUT/cuts-$way/$switched.bin --seconds 1.5
    expect $way-program-half-written 'to the USB loader' --flash $OUT/cuts-$way/$program.bin --seconds 1.5
    rm -rf $OUT/cuts-$way $OUT/$way.bin
done
