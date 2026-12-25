#!/bin/bash
# The installer and the restorer on an emulated flash that already starts one of our programs: the update, starts from what it leaves, the
# update stopped at several points and run again, and the way back to the stock flash, byte for byte. Host only: no USB, no camera.
#   run_emu_checks.sh [OLD.elf]     the program that is in the flash before the update; the demo if not given
# The new program is camera-app's. The starter is the one that is in the cameras (../flashboot/installed).
# Leaves the installer built with that program in build/installer.elf.
set -euo pipefail
cd "$(dirname "$0")/../.."
OLD=${1:-rust-sdk/demo/build/demo.elf} NEW=rust-sdk/camera-app/build/camera.elf
OUT=rust-sdk/flashwrite/emu-out BUILD=rust-sdk/flashwrite/build
STARTER="--starter rust-sdk/flashboot/installed/flashboot.elf"
EMU=emu/target/release/vpcemu
# seconds at which the update is stopped: SHUTTER at 10, each sector takes a third of a second. Whole meanwhile is the small program, but for
# the first and the last second.
STOPS="10.6 12 15 25 38"
rm -rf $OUT; mkdir -p $OUT
python3 tools/flash_image.py $STARTER build $OLD $OUT/old.bin
python3 tools/flash_image.py $STARTER build $NEW $OUT/new.bin
# what an update makes of it: a longer old program leaves its last sectors after the new one's, where nothing reads them
python3 - $OUT <<'P'
import sys
old, new = (bytearray(open(f'{sys.argv[1]}/{n}.bin', 'rb').read()) for n in ('old', 'new'))
end = 0x83000 + 12 + int.from_bytes(new[0x83004:0x83008], 'little') + 4095 & ~4095
new[end:0xd7000] = old[end:0xd7000]
open(f'{sys.argv[1]}/updated.bin', 'wb').write(new)
P
tools/vpc/target/release/vpc build rescue > $OUT/build-rescue.txt 2>&1 || { cat $OUT/build-rescue.txt; exit 1; }
python3 tools/flash_image.py payload $OUT/new.bin $OUT/payload
FLASH_PAYLOAD=$PWD/$OUT/payload tools/vpc/target/release/vpc build installer restorer > $OUT/build.txt 2>&1 || { cat $OUT/build.txt; exit 1; }

expect() {      # NAME TEXT: its log must have TEXT
    if grep -aq -- "$2" $OUT/$1.log; then echo "ok $1: $2"; else echo "PROBLEM: $1: no '$2'"; fi
}
same() { if cmp -s "$1" "$2"; then echo "ok $3"; else echo "PROBLEM: $3: $1 and $2 differ"; fi; }
write() {       # NAME PROGRAM FLASH SECONDS: SHUTTER as soon as it is asked for; the flash as it is after SECONDS in NAME.bin
    # the chip busy as long as its datasheet allows, or nearly; a computer on the cable
    $EMU $BUILD/$2.elf --flash $3 --timer3 --te-ms 16.7 --usb $OUT/usb-$1 --allow-flash-writes --flash-out $OUT/$1.bin --flash-ms 300,3 \
        --key 10:SHUTTER:0.2 --seconds $4 --shot 9.5:$OUT/$1-asks.png --shot $4:$OUT/$1-end.png > $OUT/$1.log 2>&1 || true
}
start() {       # NAME FLASH [emulator options]: from the BootROM, with noise in the RAM
    local name=$1 flash=$2; shift 2
    $EMU --flash $flash --sram-noise --guard-boot --restart --timer3 --te-ms 16.7 --sensors --dvp --adc1 812 --paper-sensor present "$@" > $OUT/$name.log 2>&1 || true
}

write update installer $OUT/old.bin 60 &
for at in $STOPS; do write stopped-$at installer $OUT/old.bin $at & done
wait
expect update 'an update of the program'
expect update 'DONE, all read back'
same $OUT/update.bin $OUT/updated.bin 'update: the flash is the image'

# a photo, saved and printed; then a program started and left
python3 emu/tools/mkfat32.py $OUT/card.img APPS/demo.elf=rust-sdk/demo/build/demo.elf > /dev/null
printf 'print=1\n' > $OUT/print.cfg
python3 emu/tools/mkfat32.py $OUT/card-print.img CAMERA.CFG=$OUT/print.cfg > /dev/null
start photo $OUT/update.bin --sd $OUT/card-print.img --key 5:SHUTTER:0.2 --key 7:SHUTTER:0.2 --seconds 32 --paper $OUT/paper.png &
start program $OUT/update.bin --sd $OUT/card.img --key 5:DOWN:0.1 --key 5.4:DOWN:0.1 --key 5.8:DOWN:0.1 --key 6.3:SHUTTER:0.2 --key 8:SHUTTER:0.2 \
    --key 12:POWER:2.5 --seconds 17 --shot 16.5:$OUT/program-back.png &
for at in $STOPS; do
    start start-$at $OUT/stopped-$at.bin --seconds 3 &
    write again-$at installer $OUT/stopped-$at.bin 60 &
done
write restore restorer $OUT/update.bin 160 &
# the application starts a program by itself, once
python3 emu/tools/mkfat32.py $OUT/card-auto.img APPS/autostart.elf=rust-sdk/demo/build/demo.elf > /dev/null
start auto $OUT/update.bin --sd $OUT/card-auto.img --key 9:POWER:2.5 --seconds 16 &
# the installer started from the camera application's list, as on the camera: no loader needed. POWER then leaves it.
python3 emu/tools/mkfat32.py $OUT/card-list.img APPS/camera.elf=$NEW APPS/installer.elf=$BUILD/installer.elf > /dev/null
list="--key 4:DOWN:0.1 --key 4.4:DOWN:0.1 --key 4.8:DOWN:0.1 --key 5.3:SHUTTER:0.2"
flags="--timer3 --te-ms 16.7 --restart --usb $OUT/usb-list --allow-flash-writes --flash-ms 300,3 --sd $OUT/card-list.img"
if grep -aq 'Applications\|applications' $OLD; then      # the old program is the camera application: camera.elf is first in its list
    $EMU --flash $OUT/old.bin --sram-noise $flags $list --key 6.5:DOWN:0.1 --key 7.5:SHUTTER:0.2 --key 17:SHUTTER:0.2 --key 52:POWER:2.5 --seconds 60 --flash-out $OUT/list.bin > $OUT/list.log 2>&1 &
else
    $EMU $NEW --flash $OUT/old.bin $flags $list --key 7.5:SHUTTER:0.2 --key 17:SHUTTER:0.2 --key 52:POWER:2.5 --seconds 60 --flash-out $OUT/list.bin > $OUT/list.log 2>&1 &
fi
wait
BUILD_ID=$(python3 -c 'import sys; sys.path.insert(0, "tools"); import program_file; print(program_file.load(sys.argv[1])[1])' $NEW)
expect photo "camera: build $BUILD_ID"
expect photo 'PHO00001.JPG written'
expect photo 'print Ok(Report'
expect program 'VPC-DEMO: MENU'
expect program 'back to the launcher'
[ "$(grep -ac "camera: build $BUILD_ID" $OUT/program.log)" = 2 ] && ! grep -aq 'restarting from the flash' $OUT/program.log && echo 'ok program: back without a restart' || echo 'PROBLEM: program: not back as it should'
for at in $STOPS; do
    if cmp -s $OUT/stopped-$at.bin $OUT/updated.bin || cmp -s $OUT/stopped-$at.bin $OUT/old.bin; then echo "PROBLEM: stopped-$at: not in the middle of the writing"; fi
    if [ $at = 10.6 ]; then expect start-$at 'to the USB loader'      # by the starter, which on a camera is not known to work
    else expect start-$at 'program loaded'; expect start-$at 'BootROM loader entered, stack 00004'; fi
    expect again-$at 'an update of the program'
    same $OUT/again-$at.bin $OUT/updated.bin "again-$at: the second run finishes"
done
expect auto 'autostart: APPS/autostart.elf'
expect auto 'VPC-DEMO: MENU'
expect auto 'autostart: not after a program'
expect list 'an update of the program'
expect list 'DONE, all read back'
same $OUT/list.bin $OUT/updated.bin 'list: the flash is the image'
expect list "camera: build $BUILD_ID"
expect restore 'DONE'
same $OUT/restore.bin dumps/stock-flash.bin 'restore: the stock flash, byte for byte'
