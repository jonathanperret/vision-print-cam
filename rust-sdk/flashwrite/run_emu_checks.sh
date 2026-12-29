#!/bin/bash
# The installer and the restorer on an emulated flash: from layout 1 in its two runs, from layout 2 (`upgrade`), and an update of layout 3, starter
# and program; each of them stopped at several points and run again, starts from what they leave, what is refused, and the way back to the stock flash, byte for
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
# runs stopped at so many seconds: SHUTTER is at 10; the program takes until 16 (every sector is read, 12 are written), the starter's second place until 19, its
# first until 23. (Around the chooser: every state is started in ../flashboot/run_emu_checks.sh.)
STOPPED="first-12.5 upgrade-10.6 upgrade-17.5 upgrade-20.5 update-10.6 update-17.5 update-20.5"
rm -rf $OUT; mkdir -p $OUT
# what the installer and the restorer may change, and that every other place is refused: on this computer
if mine guard 1; then
    if rustc --edition 2024 --test -O rust-sdk/flashwrite/src/guard.rs -o $OUT/guard-test > $OUT/guard.txt 2>&1 && $OUT/guard-test >> $OUT/guard.txt 2>&1; then echo "ok guard"
    else echo "PROBLEM: guard: src/guard.rs"; tail -20 $OUT/guard.txt; fi
fi
$IMAGE build $OLD $OUT/one.bin --layout 1           # what is there before
$IMAGE build $OLD $OUT/demo.bin --layout 2 --from $OUT/one.bin
$IMAGE --starter rust-sdk/flashboot/installed/flashboot-layout2.elf build $OLD $OUT/before.bin --from $OUT/demo.bin     # layout 3 with another starter
$IMAGE build $NEW $OUT/two.bin --from $OUT/one.bin  # what the installer makes of each
$IMAGE build $NEW $OUT/upgraded.bin --from $OUT/demo.bin
$IMAGE build $NEW $OUT/updated.bin --from $OUT/before.bin
python3 - $OUT <<'P'
import sys
def image(name): return bytearray(open(name if '/' in name else f'{sys.argv[1]}/{name}.bin', 'rb').read())
one, two, demo, upgraded, before, updated, stock = map(image, ('one', 'two', 'demo', 'upgraded', 'before', 'updated', 'dumps/stock-flash.bin'))
AT, STARTERS, SECTOR = 0x0e3000, 0x39000, 4096
pairs = (two, one), (upgraded, demo), (updated, before)
program = [a for a in range(AT, 0x1f8000, SECTOR) if all(new[a:a + SECTOR] != old[a:a + SECTOR] for new, old in pairs)]
def nearly(new, old, those):    # `new`, but `old` in those sectors
    made = bytearray(new)
    for a in those: made[a:a + SECTOR] = old[a:a + SECTOR]
    return made
some = program[:5] + program[len(program) // 2:][:2] + program[-5:]
assert len(set(some)) == 12
first, upgrade, update = (old[:AT] + nearly(new, old, some)[AT:] for new, old in pairs)
restore = nearly(stock, two, [*range(0, STARTERS, SECTOR), *some])
lost, found = bytearray(before), bytearray(update)
for data in lost, found: data[0x5000:0x6000] = b'\xff' * SECTOR     # an update that was stopped in the first place, by an installer with another starter
two[0x28:0x2c] = (994).to_bytes(4, 'little')        # after the first run: the header still the stock one
demo[0x3100] ^= 1                                   # another starter in layout 2
before[0x12700] ^= 1                                # another chooser
for name, data in (('jumped', two), ('another', demo), ('chooser', before), ('lost', lost), ('nearly-found', found),
                   ('nearly-first', first), ('nearly-upgrade', upgrade), ('nearly-update', update), ('nearly-restore', restore)):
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
stopped() {     # first|upgrade|update SECONDS FLASH
    write $1-$2 installer $3 $2
    start start-$1-$2 $OUT/$1-$2.bin --usb $OUT/usb-start-$1-$2 --seconds 3 &
    write again-$1-$2 installer $OUT/$1-$2.bin 24
    wait
}
# the installer started from the camera application's list, as on the camera: no loader needed. POWER then leaves it, for the new program.
list() {
    $EMU $NEW --flash $OUT/nearly-upgrade.bin --timer3 --te-ms 16.7 --restart --usb $OUT/usb-list --allow-flash-writes --flash-skip --flash-ms 60,0.7 --sd $OUT/card-list.img \
        $down --key 19:SHUTTER:0.2 --key 32:POWER:2.5 --seconds 38 --flash-out $OUT/list.bin > $OUT/list.log 2>&1 || true
}
# (`mine`: about how many seconds are emulated in all)
# whole, with the chip as slow as its datasheet allows or nearly; the second run; the way back
if mine first 45; then write first installer $OUT/nearly-first.bin 45 300,3 & fi
if mine found 26; then write found installer $OUT/nearly-found.bin 26 & fi
if mine start-lost 3; then start start-lost $OUT/lost.bin --usb $OUT/usb-start-lost --seconds 3 & fi
if mine second 12; then write second installer $OUT/jumped.bin 12 & fi
if mine restore 30; then write restore restorer $OUT/nearly-restore.bin 30 60,0.7 14 & fi
# the camera application from the flash after the first run (programs started from there, and left: ../camera-app)
if mine between 3; then start between $OUT/jumped.bin $on --seconds 3 & fi
for name in $STOPPED; do
    if mine $name 40; then stopped ${name%-*} ${name#*-} $OUT/nearly-${name%-*}.bin & fi
done
if mine list 38; then list & fi
if mine stock 12; then write stock installer dumps/stock-flash.bin 12 & fi
if mine other 12; then write other installer $OUT/another.bin 12 & fi
if mine chooser-other 12; then write chooser-other installer $OUT/chooser.bin 12 & fi
wait

BUILD_ID=$(python3 -c 'import sys; sys.path.insert(0, "tools"); import program_file; print(program_file.load(sys.argv[1])[1])' $NEW)
if ours first; then
    expect first 'DONE, all read back: the new starter is in'
    same $OUT/first.bin $OUT/jumped.bin 'first: the flash is the image, but for the header'
fi
if ours between; then
    expect between "camera: build $BUILD_ID"
fi
if ours second; then
    expect second 'DONE, read back: all of the new layout is in'
    same $OUT/second.bin $OUT/two.bin 'second: the flash is the image'
fi
if ours restore; then
    expect restore 'DONE: the flash is stock again'
    same $OUT/restore.bin dumps/stock-flash.bin 'restore: the stock flash, byte for byte'
fi
if ours list; then
    expect list 'a new one, and room for two'
    expect list 'DONE, all read back'
    # the new program has started since, and has put the settings and nothing else in their sector (0x1fa000)
    python3 - $OUT/list.bin $OUT/upgraded.bin <<'P' && echo 'ok list: the flash is the image, and the settings' || echo 'PROBLEM: list: the flash is not the image with the settings'
import sys
got, image = (open(p, 'rb').read() for p in sys.argv[1:])
at = 0x1fa000
assert got[:at] + got[at + 0x1000:] == image[:at] + image[at + 0x1000:]
assert got[at:at + 4] == b'VPCK' and image[at:at + 0x1000] == b'\xff' * 0x1000
P
    [ "$(grep -ac "camera: build $BUILD_ID" $OUT/list.log)" = 2 ] && echo 'ok list: the new program after POWER' || echo 'PROBLEM: list: the new program does not start after POWER'
fi
if ours stock; then
    expect stock 'it needs layout 1 first'
    expect stock 'flash not changed'
fi
if ours other; then
    expect other 'the starter that runs is not known'
    expect other 'flash not changed'
fi
if ours chooser-other; then
    expect chooser-other 'the starter that runs is not known'
    expect chooser-other 'flash not changed'
fi
if ours start-lost; then expect start-lost 'VPC-DEMO: MENU'; fi
if ours found; then
    expect found 'FW first place: sector 005000'
    same $OUT/found.bin $OUT/updated.bin 'found: the flash is the image'
fi
for name in $STOPPED; do
    ours $name || continue
    case $name in
        first-*) done=jumped starts='VPC-DEMO: MENU' ;;
        upgrade-*) done=upgraded ;;
        update-*) done=updated ;;
    esac
    case $name in
        first-*) ;;
        *-10.6) starts='BootROM loader entered, stack 00004' ;;     # the program half written
        *) starts="camera: build $BUILD_ID" ;;
    esac
    if cmp -s $OUT/$name.bin $OUT/nearly-${name%-*}.bin || cmp -s $OUT/$name.bin $OUT/$done.bin; then echo "PROBLEM: $name: not in the middle of the writing"; fi
    expect start-$name "$starts"
    same $OUT/again-$name.bin $OUT/$done.bin "again-$name: the second run finishes"
done
