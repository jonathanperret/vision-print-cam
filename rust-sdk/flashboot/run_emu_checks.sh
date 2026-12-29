#!/bin/bash
# The starter and tools/flash_image.py: whole flash images started from the BootROM, with noise in the RAM. Host only: no USB, no camera,
# nothing writes a flash. Every way into the starter, with the demo as the program, and the flash as each point where an install over the stock flash,
# or the change of the starter, can stop leaves it.
set -euo pipefail
cd "$(dirname "$0")/../.."
OUT=rust-sdk/flashboot/emu-out DEMO=rust-sdk/demo/build/demo.elf
EMU="emu/target/release/vpcemu --sram-noise"
rm -rf $OUT; mkdir -p $OUT
touch rust-sdk/flashboot/src/main.rs; tools/vpc/target/release/vpc build flashboot > $OUT/build.txt 2>&1 || { cat $OUT/build.txt; exit 1; }
run() {         # NAME [emulator options]
    local name=$1; shift
    $EMU "$@" > $OUT/$name.log 2>&1 || true
}
has() {         # NAME TEXT: its log has it
    if grep -aq -- "$2" $OUT/$1.log; then echo "ok $1: $2"; else echo "PROBLEM: $1: no '$2'"; fi
}
never() {
    if grep -aq -- "$2" $OUT/$1.log; then echo "PROBLEM: $1: '$2'"; else echo "ok $1: no $2"; fi
}
python3 tools/flash_image.py build $DEMO $OUT/new.bin
python3 tools/flash_image.py verify $OUT/new.bin $DEMO
python3 tools/flash_image.py --starter rust-sdk/flashboot/installed/flashboot.elf build $DEMO $OUT/kept.bin   # with the starter that the cameras have
# a program that is not whole, or that is not there at all
python3 - $OUT <<'P2'
import sys
image = open(f'{sys.argv[1]}/new.bin', 'rb').read()
for name, at, data in (('broken', 0xe4800, bytes(16)), ('none', 0xe3000, b'\xff' * 4096)):
    open(f'{sys.argv[1]}/{name}.bin', 'wb').write(image[:at] + data + image[at + len(data):])
P2
# the flash as each point where the writing can stop leaves it: over the stock flash, and over another starter
python3 tools/flash_image.py cuts dumps/stock-flash.bin $OUT/new.bin $OUT/cuts/stock
python3 tools/flash_image.py cuts $OUT/kept.bin $OUT/new.bin $OUT/cuts/update
# the same steps from the RAM, as the run on the camera that writes nothing (rehearsal.py)
(touch rust-sdk/flashboot/src/main.rs && cd rust-sdk/flashboot && cargo build --features from-ram) > $OUT/build-ram.txt 2>&1 || { cat $OUT/build-ram.txt; exit 1; }
python3 rust-sdk/flashboot/rehearsal.py $DEMO $OUT/rehearsal.elf > $OUT/rehearsal.txt
# and the usual one again, linked anew
touch rust-sdk/flashboot/src/main.rs; tools/vpc/target/release/vpc build flashboot > $OUT/build.txt 2>&1

on="--flash $OUT/new.bin --guard-boot"
cable() { echo "--usb $OUT/usb-$1"; }
run held $on --seconds 3 --key 0:POWER:1.8 &
run early $on --seconds 3 --key 0:POWER:0.8 &
run tapped $on --seconds 3 --key 0:POWER:0.17 &
run plugged $on $(cable plugged) --seconds 3 &
run alarm $on --seconds 3 --alarm-wake &
run back $on $(cable back) --seconds 2 --key 0:BACK:2 &
run broken --flash $OUT/broken.bin $(cable broken) --seconds 1.5 &
run none --flash $OUT/none.bin $(cable none) --seconds 1.5 &
wait
# the program is the emulator's first argument
emu/target/release/vpcemu $OUT/rehearsal.elf --sram-noise --seconds 3.5 > $OUT/rehearsal.log 2>&1 &
# Over the stock flash: up to the end of the program the stock firmware starts (4 s: up to its look at the card); from the second copy of the starter
# to the jump nothing does, and nothing is started
export EMU
cut() {
    case $1 in
        */stock/0000-before | */stock/*-program-*) $EMU --flash $1.bin --usb $1.usb --seconds 4 > $1.log 2>&1 < /dev/null || true ;;
        *) $EMU --flash $1.bin --guard-boot --usb $1.usb --seconds 3 > $1.log 2>&1 < /dev/null || true ;;
    esac
}
export -f cut
for from in stock update; do sed "s|^|$OUT/cuts/$from/|" $OUT/cuts/$from/cuts.txt; done | grep -v -E '/stock/.*-(spare|entry)-|-jump-value-' > $OUT/cuts/all.txt
xargs -P 6 -n 1 bash -c 'cut $0' < $OUT/cuts/all.txt
wait

has held 'started by Held'
has held 'VPC-DEMO: MENU'
has early 'VPC-DEMO: MENU'
has tapped 'POWER let go: off'
has tapped 'power-off sequence sent'
never tapped 'FLASHBOOT: screen'
never tapped 'to the program'
has plugged 'started by Alone'
has plugged 'VPC-DEMO: MENU'
has alarm 'started by Alarm'
has alarm 'VPC-DEMO: MENU'
has back 'BootROM loader entered, stack 00004'
never back 'to the program'
for name in broken none; do
    has $name 'once more, slowly'
    has $name 'BootROM loader entered, stack 00004'
    never $name 'to the program'
done
states=0
while read -r name; do
    states=$((states + 1))
    case $name in
        */stock/0000-before | */stock/*-program-*) grep -aq 'SD command 41' $name.log || echo "PROBLEM: ${name#"$OUT"/}: the stock firmware does not start" ;;
        *) grep -aq 'VPC-DEMO: MENU' $name.log || echo "PROBLEM: ${name#"$OUT"/}: nothing starts" ;;
    esac
done < $OUT/cuts/all.txt
if [ $states -ge 30 ]; then echo "ok cuts: $states states started"; else echo "PROBLEM: only $states states"; fi
grep -q -- '-spare-done' $OUT/cuts/stock/cuts.txt && grep -q -- '-jump-done' $OUT/cuts/all.txt || echo 'PROBLEM: cuts: the jump is not among them'
has rehearsal 'VPC-DEMO: MENU'
rm -r $OUT/cuts
