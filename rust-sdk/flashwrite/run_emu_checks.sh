#!/bin/bash
# The installer and the restorer on an emulated flash: over the stock flash (`first`) and over an install (`update`), starter and program; each
# of them stopped at several points and run again, starts from what they leave, what is refused, and the way back to the stock flash, byte for
# byte. Host only: no USB, no camera.
# What is written is a few sectors of each kind: a flash that holds the rest already, as an interrupted run leaves it (`nearly`), is where they start.
# All side by side: a run is checked to leave a given image, and what follows it starts from that image. SHARE=1/2: half of them (tools/share.sh).
# The new program is camera-app's, the one before it the demo. Leaves the installer built with that program in build/installer.elf.
set -euo pipefail
cd "$(dirname "$0")/../.."
. tools/share.sh
OLD=rust-sdk/demo/build/demo.elf NEW=rust-sdk/camera-app/build/camera.elf
OUT=rust-sdk/flashwrite/emu-out BUILD=rust-sdk/flashwrite/build
EMU=emu/target/release/vpcemu
IMAGE="python3 tools/flash_image.py"
KEPT=rust-sdk/flashboot/installed/flashboot.elf     # the starter that the cameras have
# runs stopped at so many seconds: SHUTTER is at 10; the program takes until 16 (every sector is read, 12 are written), the starter's second place until 19,
# then the jump, and its first place until 23. Over the stock flash, 12.5 is in the program, 17.5 where nothing starts, 20.5 after the jump.
STOPPED="first-12.5 first-17.5 first-20.5 update-10.6 update-17.5 update-20.5"
rm -rf $OUT; mkdir -p $OUT
# what the installer and the restorer may change, and that every other place is refused: on this computer
if mine guard 1; then
    if rustc --edition 2024 --test -O rust-sdk/flashwrite/src/guard.rs -o $OUT/guard-test > $OUT/guard.txt 2>&1 && $OUT/guard-test >> $OUT/guard.txt 2>&1; then echo "ok guard"
    else echo "PROBLEM: guard: src/guard.rs"; tail -20 $OUT/guard.txt; fi
fi
$IMAGE --starter $KEPT build $OLD $OUT/before.bin   # what is there before an update
$IMAGE build $NEW $OUT/new.bin                      # what the installer makes of it, and of the stock flash
python3 - $OUT <<'P'
import sys
def image(name): return bytearray(open(name if '/' in name else f'{sys.argv[1]}/{name}.bin', 'rb').read())
new, before, stock = map(image, ('new', 'before', 'dumps/stock-flash.bin'))
AT, STARTERS, SECTOR = 0x0e3000, 0x39000, 4096
pairs = (new, stock), (new, before)
program = [a for a in range(AT, 0x1f8000, SECTOR) if all(new[a:a + SECTOR] != old[a:a + SECTOR] for new, old in pairs)]
def nearly(new, old, those):    # `new`, but `old` in those sectors
    made = bytearray(new)
    for a in those: made[a:a + SECTOR] = old[a:a + SECTOR]
    return made
some = program[:5] + program[len(program) // 2:][:2] + program[-5:]
assert len(set(some)) == 12
first, update = (old[:AT] + nearly(new, old, some)[AT:] for new, old in pairs)
restore = nearly(stock, new, [*range(0, STARTERS, SECTOR), *some])
lost, found, chooser = bytearray(before), bytearray(update), bytearray(before)
for data in lost, found: data[0x5000:0x6000] = b'\xff' * SECTOR     # an update that was stopped in the first place, by an installer with another starter
chooser[0x12700] ^= 1                               # another chooser
for name, data in (('chooser', chooser), ('lost', lost), ('nearly-found', found),
                   ('nearly-first', first), ('nearly-update', update), ('nearly-restore', restore)):
    open(f'{sys.argv[1]}/{name}.bin', 'wb').write(data)
P
$IMAGE payload $OUT/new.bin $OUT/payload
FLASH_PAYLOAD=$PWD/$OUT/payload tools/vpc/target/release/vpc build installer restorer > $OUT/build.txt 2>&1 || { cat $OUT/build.txt; exit 1; }

expect() {      # NAME TEXT: its log must have TEXT
    if grep -aq -- "$2" $OUT/$1.log; then echo "ok $1: $2"; else echo "PROBLEM: $1: no '$2'"; fi
}
same() { if cmp -s "$1" "$2"; then echo "ok $3"; else echo "PROBLEM: $3: $1 and $2 differ"; fi; }
write() {       # NAME PROGRAM FLASH SECONDS [ERASE,PAGE [AT]]: SHUTTER at AT, once it is asked for; the flash as it is after SECONDS in NAME.bin
    # a computer on the cable; the chip's usual times, or those given
    $EMU $BUILD/$2.elf --flash $3 --timer3 --te-ms 16.7 --usb $OUT/usb-$1 --allow-flash-writes --flash-skip --flash-out $OUT/$1.bin --flash-ms ${5:-60,0.7} \
        --key ${6:-10}:SHUTTER:0.2 --seconds $4 --shot 9.5:$OUT/$1-asks.png --shot $4:$OUT/$1-end.png > $OUT/$1.log 2>&1 || true
}
start() {       # NAME FLASH [emulator options]: from the BootROM, with noise in the RAM
    local name=$1 flash=$2; shift 2
    $EMU --flash $flash --sram-noise --guard-boot --restart --timer3 --te-ms 16.7 --sensors --dvp --adc1 812 --paper-sensor present "$@" > $OUT/$name.log 2>&1 || true
}
on="--key 0:POWER:1.8"
down="--key 5:DOWN:0.1 --key 5.4:DOWN:0.1 --key 5.8:DOWN:0.1 --key 6.3:SHUTTER:0.2 --key 8:SHUTTER:0.2"

python3 emu/tools/mkfat32.py $OUT/card-list.img APPS/installer.elf=$BUILD/installer.elf > /dev/null

# a run stopped at so many seconds, a start from what it leaves, and the second run
stopped() {     # first|update SECONDS FLASH
    write $1-$2 installer $3 $2
    if [ $1-$2 = first-12.5 ]; then     # the stock firmware, which the guard of our own images does not fit
        $EMU --flash $OUT/$1-$2.bin --sram-noise --seconds 4 > $OUT/start-$1-$2.log 2>&1 &
    else
        start start-$1-$2 $OUT/$1-$2.bin --usb $OUT/usb-start-$1-$2 --seconds 3 &
    fi
    write again-$1-$2 installer $OUT/$1-$2.bin 24
    wait
}
# the installer started from the camera application's list, as on the camera: no loader needed. POWER then leaves it, for the new program.
list() {
    $EMU $NEW --flash $OUT/nearly-update.bin --timer3 --te-ms 16.7 --restart --usb $OUT/usb-list --allow-flash-writes --flash-skip --flash-ms 60,0.7 --sd $OUT/card-list.img \
        $down --key 19:SHUTTER:0.2 --key 32:POWER:2.5 --seconds 38 --flash-out $OUT/list.bin > $OUT/list.log 2>&1 || true
}
# (`mine`: about how many seconds are emulated in all)
# whole, with the chip as slow as its datasheet allows or nearly; the way back
if mine first 45; then write first installer $OUT/nearly-first.bin 45 300,3 & fi
if mine found 26; then write found installer $OUT/nearly-found.bin 26 & fi
if mine start-lost 3; then start start-lost $OUT/lost.bin --usb $OUT/usb-start-lost --seconds 3 & fi
if mine restore 30; then write restore restorer $OUT/nearly-restore.bin 30 60,0.7 14 & fi
for name in $STOPPED; do
    if mine $name 40; then stopped ${name%-*} ${name#*-} $OUT/nearly-${name%-*}.bin & fi
done
if mine list 38; then list & fi
if mine chooser-other 12; then write chooser-other installer $OUT/chooser.bin 12 & fi
wait

BUILD_ID=$(python3 -c 'import sys; sys.path.insert(0, "tools"); import program_file; print(program_file.load(sys.argv[1])[1])' $NEW)
if ours first; then
    expect first 'A first install, over stock'
    expect first 'DONE, all read back'
    same $OUT/first.bin $OUT/new.bin 'first: the flash is the image'
fi
if ours restore; then
    expect restore 'DONE: the flash is stock again'
    same $OUT/restore.bin dumps/stock-flash.bin 'restore: the stock flash, byte for byte'
fi
if ours list; then
    expect list 'Our starter is in: an update'
    expect list 'DONE, all read back'
    # the new program has started since, and has put the settings and nothing else in their sector (0x1fa000)
    python3 - $OUT/list.bin $OUT/new.bin <<'P' && echo 'ok list: the flash is the image, and the settings' || echo 'PROBLEM: list: the flash is not the image with the settings'
import sys
got, image = (open(p, 'rb').read() for p in sys.argv[1:])
at = 0x1fa000
assert got[:at] + got[at + 0x1000:] == image[:at] + image[at + 0x1000:]
assert got[at:at + 4] == b'VPCK' and image[at:at + 0x1000] == b'\xff' * 0x1000
P
    [ "$(grep -ac "camera: build $BUILD_ID" $OUT/list.log)" = 2 ] && echo 'ok list: the new program after POWER' || echo 'PROBLEM: list: the new program does not start after POWER'
fi
if ours chooser-other; then
    expect chooser-other 'the sector that starts the camera is not ours'
    expect chooser-other 'flash not changed'
fi
if ours start-lost; then expect start-lost 'VPC-DEMO: MENU'; fi
if ours found; then
    expect found 'FW first place: sector 005000'
    same $OUT/found.bin $OUT/new.bin 'found: the flash is the image'
fi
for name in $STOPPED; do
    ours $name || continue
    case $name in
        first-12.5) starts='SD command 41' ;;                       # the stock firmware still, up to its look at the card
        first-17.5) starts= ;;                                      # nothing starts
        *-10.6) starts='BootROM loader entered, stack 00004' ;;     # the program half written
        *) starts="camera: build $BUILD_ID" ;;
    esac
    if cmp -s $OUT/$name.bin $OUT/nearly-${name%-*}.bin || cmp -s $OUT/$name.bin $OUT/new.bin; then echo "PROBLEM: $name: not in the middle of the writing"; fi
    if [ -n "$starts" ]; then expect start-$name "$starts"; fi
    same $OUT/again-$name.bin $OUT/new.bin "again-$name: the second run finishes"
done
