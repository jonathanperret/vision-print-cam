#!/bin/bash
# The starter and tools/flash_image.py: whole flash images started from the BootROM, with noise in the RAM. Host only: no USB, no camera,
# nothing writes a flash. Both ways into the starter, with the demo as the program.
set -euo pipefail
cd "$(dirname "$0")/../.."
OUT=rust-sdk/flashboot/emu-out
EMU="emu/target/release/vpcemu --sram-noise"
rm -rf $OUT; mkdir -p $OUT
touch rust-sdk/flashboot/src/main.rs; tools/vpc/target/release/vpc build flashboot > $OUT/build.txt 2>&1 || { cat $OUT/build.txt; exit 1; }
# the stock menu: its chosen picture grows and shrinks, so either of two moments of it
stock_menu() { cmp -s $OUT/stock.png $1 || cmp -s $OUT/stock-late.png $1; }
expect() {      # NAME TEXT [emulator options]: its log must have TEXT
    local name=$1 text=$2; shift 2
    $EMU "$@" > $OUT/$name.log 2>&1 || true
    if grep -aq -- "$text" $OUT/$name.log; then echo "ok $name"; else echo "PROBLEM: $name: no '$text'"; fi
}
$EMU --seconds 4.6 --shot 4.5:$OUT/stock.png > $OUT/stock.log 2>&1
$EMU --seconds 7 --shot 6.5:$OUT/stock-late.png > $OUT/stock-late.log 2>&1
for way in jump header; do
    python3 tools/flash_image.py --switch $way build rust-sdk/demo/build/demo.elf $OUT/$way.bin
    python3 tools/flash_image.py verify $OUT/$way.bin rust-sdk/demo/build/demo.elf
    on="--flash $OUT/$way.bin --guard-boot"
    expect $way-starts 'VPC-DEMO: MENU' $on --seconds 2
    expect $way-power 'VPC-DEMO: MENU' $on --seconds 2.5 --key 0:POWER:0.5
    expect $way-back 'BACK held' $on --seconds 1 --key 0:BACK:1
    # a start by the clock's alarm: nobody holds a key
    expect $way-alarm 'alarm true' $on --seconds 2.5 --alarm-wake
    expect $way-alarm-starts 'VPC-DEMO: MENU' $on --seconds 2.5 --alarm-wake
    expect $way-back-power 'BACK held' $on --seconds 1.5 --key 0:POWER:0.5 --key 0.5:BACK:0.5
    # M: the stock firmware, from this same flash, to its menu
    $EMU --flash $OUT/$way.bin --seconds 7 --key 0:M:0.2 --shot 6.5:$OUT/$way-stock.png > $OUT/$way-stock.log 2>&1 || true
    if grep -aq 'stock firmware in place' $OUT/$way-stock.log && stock_menu $OUT/$way-stock.png; then echo "ok $way-stock-on-M"; else echo "PROBLEM: $way: M does not lead to the stock menu"; fi
    # the flash as the writing leaves it: before the switch stock starts, after it our program
    rm -rf $OUT/cuts-$way
    python3 tools/flash_image.py cuts $OUT/$way.bin $OUT/cuts-$way
    part=$([ $way = jump ] && echo jump || echo switch)
    last_starter=$(grep -- '-before-after-' $OUT/cuts-$way/cuts.txt | tail -1)
    switched=$(grep -- "-$part-after-" $OUT/cuts-$way/cuts.txt | tail -1)
    $EMU --flash $OUT/cuts-$way/$last_starter.bin --seconds 4.6 --shot 4.5:$OUT/$way-before.png > $OUT/$way-before.log 2>&1 || true
    cmp -s $OUT/stock.png $OUT/$way-before.png && echo "ok $way-before-the-switch" || echo "PROBLEM: $way: stock does not start before the switch"
    expect $way-switched 'VPC-DEMO: MENU' --flash $OUT/cuts-$way/$switched.bin --seconds 2
    # a program that is not whole: the loader
    python3 -c 'import sys; d = bytearray(open(sys.argv[1], "rb").read()); d[0x83800:0x83810] = bytes(16); open(sys.argv[2], "wb").write(d)' $OUT/$way.bin $OUT/broken.bin
    expect $way-broken-program 'to the USB loader' --flash $OUT/broken.bin --seconds 1.5
    rm -rf $OUT/cuts-$way $OUT/$way.bin
done
# the same steps from the RAM, as the run on the camera that writes nothing (rehearsal.py)
(touch rust-sdk/flashboot/src/main.rs && cd rust-sdk/flashboot && cargo build --features from-ram) > $OUT/build-ram.txt 2>&1 || { cat $OUT/build-ram.txt; exit 1; }
python3 rust-sdk/flashboot/rehearsal.py rust-sdk/demo/build/demo.elf $OUT/rehearsal.elf > $OUT/rehearsal.txt
# the program is the emulator's first argument
EMU=emu/target/release/vpcemu
expect rehearsal-starts 'VPC-DEMO: MENU' $OUT/rehearsal.elf --sram-noise --seconds 2.5
# M: the stock application is read from the flash and checked. That it then runs can only be seen from a power-on (above): from the RAM the
# emulator's stock firmware does not get to its menu (the bootstrap has not run; what that means for the camera is not known)
expect rehearsal-stock-loaded 'stock firmware in place' $OUT/rehearsal.elf --sram-noise --seconds 1 --key 0:M:0.2
# without the stock mode: M does nothing, and no copy is in the image
(touch rust-sdk/flashboot/src/main.rs && cd rust-sdk/flashboot && cargo build --no-default-features) > $OUT/build-no-stock.txt 2>&1 || { cat $OUT/build-no-stock.txt; exit 1; }
python3 tools/flash_image.py --no-stock build rust-sdk/demo/build/demo.elf $OUT/no-stock.bin > $OUT/no-stock.txt
expect no-stock-starts 'VPC-DEMO: MENU' --flash $OUT/no-stock.bin --seconds 2.5 --key 0:M:0.2
rm $OUT/no-stock.bin
# and the usual one again, linked anew
touch rust-sdk/flashboot/src/main.rs; tools/vpc/target/release/vpc build flashboot > $OUT/build.txt 2>&1
