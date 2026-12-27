#!/bin/bash
# The starter and tools/flash_image.py: whole flash images started from the BootROM, with noise in the RAM. Host only: no USB, no camera,
# nothing writes a flash. Every way into the starter, with the demo as the program, and the flash as the change from layout 1 can leave it.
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
python3 tools/flash_image.py build $DEMO $OUT/old.bin --layout 1
python3 tools/flash_image.py build $DEMO $OUT/new.bin --from $OUT/old.bin
python3 tools/flash_image.py verify $OUT/new.bin $DEMO
# a program that is not whole, or that is not there at all
python3 - $OUT <<'P2'
import sys
image = open(f'{sys.argv[1]}/new.bin', 'rb').read()
for name, at, data in (('broken', 0xe4800, bytes(16)), ('none', 0xe3000, b'\xff' * 4096)):
    open(f'{sys.argv[1]}/{name}.bin', 'wb').write(image[:at] + data + image[at + len(data):])
P2
# the flash as each point where the writing can stop leaves it
python3 tools/flash_image.py cuts $OUT/old.bin $OUT/new.bin $OUT/cuts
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
export EMU OUT
# (a computer on the cable: the old starter needs no more either)
xargs -P 6 -I{} sh -c '$EMU --flash $OUT/cuts/{}.bin --usb $OUT/usb-{} --seconds 3 > $OUT/cut-{}.log 2>&1 || true' < $OUT/cuts/cuts.txt
wait

has held 'started by Held'
has held 'VPC-DEMO: MENU'
has early 'POWER let go: off'
has early 'power-off sequence sent'
never early 'to the program'
has tapped 'POWER let go: off'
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
before=0 after=0
for name in $(cat $OUT/cuts/cuts.txt); do
    log=$OUT/cut-$name.log
    if ! grep -aq 'VPC-DEMO: MENU' $log; then echo "PROBLEM: $name: nothing starts"; continue; fi
    if grep -aq 'started by Alone' $log; then after=$((after + 1)); else before=$((before + 1)); fi
done
echo "ok cuts: the old starter from $before, the new one from $after"
has rehearsal 'VPC-DEMO: MENU'
rm -r $OUT/cuts
