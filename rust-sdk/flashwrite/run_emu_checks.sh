#!/bin/bash
# The installer and the restorer on an emulated flash: from layout 1 to layout 2 in its two runs, an update of the program in layout 2, each of
# them stopped at several points and run again, starts from what they leave, what is refused, and the way back to the stock flash, byte for
# byte. Host only: no USB, no camera.
# The new program is camera-app's, the one before it the demo. Leaves the installer built with that program in build/installer.elf.
set -euo pipefail
cd "$(dirname "$0")/../.."
OLD=rust-sdk/demo/build/demo.elf NEW=rust-sdk/camera-app/build/camera.elf
OUT=rust-sdk/flashwrite/emu-out BUILD=rust-sdk/flashwrite/build
EMU=emu/target/release/vpcemu
IMAGE="python3 tools/flash_image.py"
# seconds at which a run is stopped: SHUTTER is at 10, a sector takes about a tenth of a second, the program 190 of them, the starter 27
STOPS="10.6 18 26"
rm -rf $OUT; mkdir -p $OUT
$IMAGE build $OLD $OUT/one.bin --layout 1           # what is there before
$IMAGE build $NEW $OUT/two.bin --from $OUT/one.bin  # what the two runs make of it
$IMAGE build $OLD $OUT/demo.bin --from $OUT/one.bin
$IMAGE build $NEW $OUT/updated.bin --from $OUT/demo.bin
python3 - $OUT <<'P'
import sys
two, demo = (bytearray(open(f'{sys.argv[1]}/{n}.bin', 'rb').read()) for n in ('two', 'demo'))
two[0x28:0x2c] = (994).to_bytes(4, 'little')        # after the first run: the header still the stock one
demo[0x3100] ^= 1                                   # another starter
for name, data in (('jumped', two), ('another', demo)):
    open(f'{sys.argv[1]}/{name}.bin', 'wb').write(data)
P
$IMAGE payload $OUT/two.bin $OUT/payload
FLASH_PAYLOAD=$PWD/$OUT/payload tools/vpc/target/release/vpc build installer restorer > $OUT/build.txt 2>&1 || { cat $OUT/build.txt; exit 1; }

expect() {      # NAME TEXT: its log must have TEXT
    if grep -aq -- "$2" $OUT/$1.log; then echo "ok $1: $2"; else echo "PROBLEM: $1: no '$2'"; fi
}
same() { if cmp -s "$1" "$2"; then echo "ok $3"; else echo "PROBLEM: $3: $1 and $2 differ"; fi; }
write() {       # NAME PROGRAM FLASH SECONDS [ERASE,PAGE [AT]]: SHUTTER at AT, once it is asked for; the flash as it is after SECONDS in NAME.bin
    # a computer on the cable; the chip's usual times, or those given
    $EMU $BUILD/$2.elf --flash $3 --timer3 --te-ms 16.7 --usb $OUT/usb-$1 --allow-flash-writes --flash-out $OUT/$1.bin --flash-ms ${5:-60,0.7} \
        --key ${6:-10}:SHUTTER:0.2 --seconds $4 --shot 9.5:$OUT/$1-asks.png --shot $4:$OUT/$1-end.png > $OUT/$1.log 2>&1 || true
}
start() {       # NAME FLASH [emulator options]: from the BootROM, with noise in the RAM
    local name=$1 flash=$2; shift 2
    $EMU --flash $flash --sram-noise --guard-boot --restart --timer3 --te-ms 16.7 --sensors --dvp --adc1 812 --paper-sensor present "$@" > $OUT/$name.log 2>&1 || true
}
on="--key 0:POWER:1.8"
down="--key 5:DOWN:0.1 --key 5.4:DOWN:0.1 --key 5.8:DOWN:0.1 --key 6.3:SHUTTER:0.2 --key 8:SHUTTER:0.2"

# the first runs: whole, with the chip as slow as its datasheet allows or nearly; stopped; refused
write first installer $OUT/one.bin 105 300,3 &
write update installer $OUT/demo.bin 45 &
for at in $STOPS; do
    write first-$at installer $OUT/one.bin $at &
    write update-$at installer $OUT/demo.bin $at &
done
write stock installer dumps/stock-flash.bin 12 &
write other installer $OUT/another.bin 12 &
wait
# what they leave, and the second runs
python3 emu/tools/mkfat32.py $OUT/card.img APPS/demo.elf=$OLD > /dev/null
printf 'print=1\n' > $OUT/print.cfg
python3 emu/tools/mkfat32.py $OUT/card-print.img CAMERA.CFG=$OUT/print.cfg > /dev/null
python3 emu/tools/mkfat32.py $OUT/card-auto.img APPS/autostart.elf=$OLD > /dev/null
python3 emu/tools/mkfat32.py $OUT/card-list.img APPS/installer.elf=$BUILD/installer.elf > /dev/null
write second installer $OUT/first.bin 14 &
for at in $STOPS; do
    start start-first-$at $OUT/first-$at.bin --usb $OUT/usb-sf-$at --seconds 3 &
    start start-update-$at $OUT/update-$at.bin --usb $OUT/usb-su-$at --seconds 3 &
    write again-first-$at installer $OUT/first-$at.bin 45 &
    write again-update-$at installer $OUT/update-$at.bin 45 &
done
start between $OUT/first.bin $on --seconds 3 &
wait
write restore restorer $OUT/second.bin 75 60,0.7 14 &
# a photo, saved and printed; a program started and left; one that starts by itself, once
start photo $OUT/second.bin --sd $OUT/card-print.img $on --key 5:SHUTTER:0.2 --key 7:SHUTTER:0.2 --seconds 32 --paper $OUT/paper.png &
start program $OUT/second.bin --sd $OUT/card.img $on $down --key 12:POWER:2.5 --seconds 17 --shot 16.5:$OUT/program-back.png &
start auto $OUT/second.bin --sd $OUT/card-auto.img $on --key 9:POWER:2.5 --seconds 16 &
# the installer started from the camera application's list, as on the camera: no loader needed. POWER then leaves it, for the new program.
$EMU $NEW --flash $OUT/demo.bin --timer3 --te-ms 16.7 --restart --usb $OUT/usb-list --allow-flash-writes --flash-ms 60,0.7 --sd $OUT/card-list.img \
    $down --key 19:SHUTTER:0.2 --key 52:POWER:2.5 --seconds 60 --flash-out $OUT/list.bin > $OUT/list.log 2>&1 &
wait

BUILD_ID=$(python3 -c 'import sys; sys.path.insert(0, "tools"); import program_file; print(program_file.load(sys.argv[1])[1])' $NEW)
expect first 'DONE, all read back: the new starter is in'
same $OUT/first.bin $OUT/jumped.bin 'first: the flash is the image, but for the header'
expect between "camera: build $BUILD_ID"
expect second 'DONE, read back: all of the new layout is in'
same $OUT/second.bin $OUT/two.bin 'second: the flash is the image'
expect update 'an update of the program'
expect update 'DONE, all read back'
same $OUT/update.bin $OUT/updated.bin 'update: the flash is the image'
for at in $STOPS; do
    for name in first-$at update-$at; do
        if cmp -s $OUT/$name.bin $OUT/one.bin || cmp -s $OUT/$name.bin $OUT/demo.bin || cmp -s $OUT/$name.bin $OUT/${name%-*}.bin; then echo "PROBLEM: $name: not in the middle of the writing"; fi
    done
    expect start-first-$at 'VPC-DEMO: MENU'
    expect start-update-$at 'BootROM loader entered, stack 00004'
    same $OUT/again-first-$at.bin $OUT/jumped.bin "again-first-$at: the second run finishes"
    same $OUT/again-update-$at.bin $OUT/updated.bin "again-update-$at: the second run finishes"
done
expect stock 'it needs layout 1 first'
expect stock 'flash not changed'
expect other 'another starter runs'
expect other 'flash not changed'
expect photo "camera: build $BUILD_ID"
expect photo 'PHO00001.JPG written'
expect photo 'print Ok(Report'
expect program 'VPC-DEMO: MENU'
expect program 'back to the launcher'
[ "$(grep -ac "camera: build $BUILD_ID" $OUT/program.log)" = 2 ] && ! grep -aq 'restarting from the flash' $OUT/program.log && echo 'ok program: back without a restart' || echo 'PROBLEM: program: not back as it should'
expect auto 'autostart: APPS/autostart.elf'
expect auto 'VPC-DEMO: MENU'
expect auto 'autostart: not after a program'
expect list 'an update of the program'
expect list 'DONE, all read back'
same $OUT/list.bin $OUT/updated.bin 'list: the flash is the image'
[ "$(grep -ac "camera: build $BUILD_ID" $OUT/list.log)" = 2 ] && echo 'ok list: the new program after POWER' || echo 'PROBLEM: list: the new program does not start after POWER'
expect restore 'DONE: the flash is stock again'
same $OUT/restore.bin dumps/stock-flash.bin 'restore: the stock flash, byte for byte'
