#!/bin/bash
# The card as a read-only disk while the application runs (apx::livedisk), in the emulator, its USB host reading like macOS
# (--usb-reader); about a minute. Host only: no USB, no camera.  ./run_emu_checks.sh runs it.
#   full    20 photos while the host reads the whole disk again and again: its last pass is the card as it ends, and fsck is content
#   notice  new photos shown on the return to the menu: the card taken out for 3 s, once, also if the menu is left meanwhile
#   print   a print while the host reads: the computer's questions are answered between the lines, the head gets the page
#   video   a film recorded and played back while the host reads: its reads wait for the recording, 20 s at a time
#   leave   the debug link's way in, by vendor requests: info, the log, to the loader
#   scsi    the same by the SCSI command 0xDA
#   off     POWER held: the camera looks off and the computer keeps the card; POWER again restarts it
#   hand    the card asked for (tests/hand.cam): refused while filming and printing, a film closed first, given, ejected, back
#   idle    asked for by a computer that then does nothing: back after 90 s (tests/idle.cam)
#   auto-on, stay  APPS/autostart.elf started after the second given to the computer; called off by it (`stay` of tools/camtest.py, tests/stay.cam)
#   leave-record, leave-play
#           the way to the loader while a film is recorded (it is finished first) and while one is played
#   tour    tests/tour.cam by tools/camtest.py: the computer presses the keys, reads the log and takes pictures of the screen
# The host's timing is invented, and it is not macOS: see ../../emu/core/src/usbhost.rs.
set -eu
cd "$(dirname "$0")"
ROOT=../..
OUT=emu-out/live
rm -rf $OUT; mkdir -p $OUT
PAGE=$($ROOT/tools/vpc/target/release/vpc symbol camera printer4PAGE)
python3 ../pd1000/tools/gen_scene.py busy $OUT/busy.pgm
printf 'print=1\n' > $OUT/print.cfg
python3 $ROOT/emu/tools/mkfat32.py $OUT/card.img --size-mib 40 > /dev/null
python3 $ROOT/emu/tools/mkfat32.py $OUT/card-p.img --size-mib 40 CAMERA.CFG=$OUT/print.cfg > /dev/null
python3 $ROOT/emu/tools/mkfat32.py $OUT/card-auto.img APPS/autostart.elf=../demo/build/demo.elf > /dev/null
run() {     # session, card, seconds, more arguments
    local name=$1 card=$2 seconds=$3; shift 3
    cp $OUT/$card $OUT/card-$name.img
    $ROOT/emu/target/release/vpcemu build/camera.elf --timer3 --te-ms 16.7 --sensors --dvp --scene $OUT/busy.pgm --adc1 812 -v \
        --sd $OUT/card-$name.img --sd-out $OUT/after-$name.img --usb $OUT/$name --usb-reader --seconds $seconds "$@" > $OUT/$name.log 2>&1 || true
}
keys=(--key 3:SHUTTER:0.2); for t in $(seq 6 3 63); do keys+=(--key $t:SHUTTER:0.2); done
run full card.img 200 "${keys[@]}" &
run notice card.img 36 --key 3:SHUTTER:0.2 --key 4:SHUTTER:0.2 --key 5:SHUTTER:0.2 --key 8:BACK:0.2 --key 16:SHUTTER:0.2 --key 18:BACK:0.2 \
    --key 20:SHUTTER:0.2 --key 22:SHUTTER:0.2 --key 24:BACK:0.2 --key 24.6:SHUTTER:0.2 --shot 2:$OUT/menu.png &
VPCEMU_HEAD=$OUT/print.head run print card-p.img 34 --paper-sensor present --key 3:SHUTTER:0.2 --key 6:SHUTTER:0.2 \
    --dump "$PAGE:30000:$OUT/page.raw" &
run video card.img 72 --key 3:DOWN:0.2 --key 3.6:SHUTTER:0.2 --key 6:SHUTTER:0.2 --key 32:SHUTTER:0.2 --key 35:BACK:0.2 --key 36:DOWN:0.2 \
    --key 37:SHUTTER:0.2 --key 40:SHUTTER:0.2 &
run leave card.img 12 --key 3:SHUTTER:0.2 --usb-leave 6:vendor &
run scsi card.img 12 --usb-leave 6:scsi &
run off card.img 14 --key 4:POWER:2.5 --key 10:POWER:0.4 &
run auto-on card-auto.img 8 &
film=(--key 3:DOWN:0.2 --key 3.6:SHUTTER:0.2 --key 6:SHUTTER:0.2)
run leave-record card.img 24 "${film[@]}" --usb-leave 11:vendor &
run leave-play card.img 34 "${film[@]}" --key 14:SHUTTER:0.2 --key 17:BACK:0.2 --key 18:DOWN:0.2 --key 19:SHUTTER:0.2 --key 21:SHUTTER:0.2 --usb-leave 24:vendor &
wait

# after the others: these go by the clock of this computer, which the emulator falls behind when it is busy
# tests/tour.cam as the camera would be driven (tools/camtest.py): keys, log and pictures over the way in
cp $OUT/card.img $OUT/card-tour.img
python3 $ROOT/tools/camtest.py --emulator build/camera.elf --out $OUT/tour --emu "--timer3 --te-ms 16.7 --sensors --dvp --dvp-ms 83 --scene $OUT/busy.pgm --adc1 812 --paper-sensor present --sd $OUT/card-tour.img" tests/tour.cam > $OUT/tour.txt 2>&1 &
camtest() {     # session, card, more options for the emulator
    cp $OUT/$2 $OUT/card-$1.img
    python3 $ROOT/tools/camtest.py --emulator build/camera.elf --out $OUT/$1 --emu "--timer3 --te-ms 16.7 --sensors --dvp --dvp-ms 83 --scene $OUT/busy.pgm --adc1 812 --paper-sensor present --sd $OUT/card-$1.img --sd-out $OUT/after-$1.img $3" tests/$1.cam > $OUT/$1.txt 2>&1
}
camtest hand card.img "" &
camtest idle card.img "--usb-keep" &
# a program that starts by itself, called off by the computer (`auto`: not called off)
camtest stay card-auto.img "" &
wait

expect() {   # session, then what its log must say, in this order
    local session=$1 text at=0 found; shift
    for text in "$@"; do
        found=$(tail -n +$((at + 1)) $OUT/"$session".log | grep -n -m1 -- "$text" | cut -d: -f1) || true
        if [ -z "$found" ]; then echo "PROBLEM: $session: no \"$text\"$([ $at = 0 ] || echo " after line $at of its log")"; return; fi
        at=$((at + found))
    done
    ! grep "RUST PANIC" $OUT/"$session".log | sed 's/^/PROBLEM: /' | grep . || return 0
    echo "$session: as expected"
}
start=('apx: live disk: on' 'product "JT5295 SDK Mass Storage"' 'vendor request INFO: status 0: .*"link":"' 'disk is write protected'
    'locking the medium in: refused' 'a write to it: refused' 'sense key 7, code 27' 'medium of 81920 blocks')
expect full "${start[@]}" 'PHO00001.JPG written' 'whole disk read, pass 1' 'PHO00020.JPG written' 'whole disk read, pass'
# (the computer's "medium of" line may come before the camera's "given back": its poll falls where it falls)
expect notice "${start[@]}" 'PHO00001.JPG written' 'PHO00002.JPG written' 'page menu' 'the card is taken from the computer' \
    'hears that the card is gone' 'sense key 2, code 3a' 'the card is given back' 'the computer looks again' \
    'page photo' 'page menu' 'page photo' 'PHO00003.JPG written' 'page menu' 'the card is taken from the computer' 'page photo' 'the card is given back'
expect print "${start[@]}" 'PHO00001.JPG written' 'print Ok(Report { lines: 512, fed: 80,' 'whole\|blocks read in all'
expect video "${start[@]}" 'page video' 'recording MOV00001.AVI' 'a read has waited 2[0-9]\{4\} ms' 'MOV00001.AVI: [0-9]* frames' 'recording over' 'page play back' 'playing /VIDEO/MOV00001.AVI' 'played to'
expect leave "${start[@]}" 'vendor request BOOTROM: status 0' 'usb: leaving, Loader' 'jumped to the BootROM loader'
expect scsi "${start[@]}" 'command 0xDA: taken' 'usb: leaving, Loader' 'jumped to the BootROM loader'
expect off "${start[@]}" 'apx: power off' 'apx: off, the computer keeps the camera' 'blocks read in all\|whole disk read' 'apx: POWER: restarting' 'watchdog reset requested'
expect leave-record "${start[@]}" 'recording MOV00001.AVI' 'the film is finished first' 'MOV00001.AVI: [0-9]* frames' 'usb: leaving, Loader' 'jumped to the BootROM loader'
expect leave-play "${start[@]}" 'playing /VIDEO/MOV00001.AVI' 'vendor request BOOTROM: status 0' 'played to' 'usb: leaving, Loader' 'jumped to the BootROM loader'
expect auto-on 'product "JT5295 SDK Debug"' 'autostart: PRINT calls it off' 'autostart: APPS/autostart.elf' 'starting autostart.elf' 'VPC-DEMO: MENU'
for t in hand idle stay; do
    grep -q '^PASS' $OUT/$t.txt && echo "$t (camtest.py): as expected" || { echo "PROBLEM: $t (camtest.py)"; grep -A2 '^FAIL' $OUT/$t.txt; tail -3 $OUT/$t.txt; }
done

# once for each return to the menu with new files: not while taking photos, not on a return with nothing new
[ "$(grep -c 'the card is taken from the computer' $OUT/notice.log)" = 2 ] || echo "PROBLEM: notice: the card was not taken out twice"
! sed -n '/page photo/,/page menu/p' $OUT/notice.log | head -20 | grep -q 'card is taken' || echo "PROBLEM: notice: told while in Photo"
# Apple's poll gives up after 10 s, its reads and writes after 30 s
for f in $OUT/*.log; do
    awk -v f="$f" '/longest wait so far for TEST UNIT READY/ && $(NF-1) >= 5000 { print "PROBLEM: " f ": " $0 }
        /longest wait so far for a read/ && $(NF-1) >= 25000 { print "PROBLEM: " f ": " $0 }' "$f"
done
# file by file: the log goes on being written to the card, after the host's last pass too
python3 - $OUT/full/disk.img $OUT/after-full.img <<'PY' || echo "PROBLEM: full: what the host read last has not the files the card ended with"
import sys; sys.path.insert(0, '../devices/tools'); sys.dont_write_bytecode = True
from check_cards import Fat32
read, card = ({n: d for n, d in Fat32(p).files().items() if not n.endswith('.LOG')} for p in sys.argv[1:])
print('%d files in the last pass, as on the card' % len(card) if read == card else 'differ: %s' % sorted(n for n in read.keys() | card.keys() if read.get(n) != card.get(n)))
sys.exit(read != card or len(card) < 20)
PY
fsck() { dd if="$1" of=$OUT/volume.bin bs=512 skip=2048 2> /dev/null
    if command -v fsck_msdos > /dev/null; then fsck_msdos -n $OUT/volume.bin; else fsck.fat -n $OUT/volume.bin; fi; }
if command -v fsck_msdos > /dev/null || command -v fsck.fat > /dev/null; then
    for image in $OUT/full/disk.img $OUT/after-notice.img $OUT/after-print.img $OUT/after-video.img $OUT/after-hand.img; do
        # the log grows without the computer being told (apx::card::unnoticed): what it read last may have the log's new size
        # and not yet its new cluster
        if fsck $image > $OUT/fsck.txt 2>&1; then echo "fsck $image: clean"
        elif grep -q 'size of /CAMERA.LOG' $OUT/fsck.txt && [ "$(grep -ciE 'warning: [a-z]|error|truncate|lost|cross' $OUT/fsck.txt)" -le 3 ]; then
            echo "fsck $image: only the growing log's size"
        else echo "PROBLEM: fsck $image"; cat $OUT/fsck.txt; fi
    done
else
    echo "no fsck for FAT here: the images are not checked"
fi
grep -q '^PASS' $OUT/tour.txt && echo "tour (camtest.py): as expected" || { echo "PROBLEM: tour (camtest.py)"; grep -A2 '^FAIL' $OUT/tour.txt; tail -3 $OUT/tour.txt; }
python3 ../apx/tools/check_head.py $OUT/print.head --buffer $OUT/page.raw --lines 512 --expect-lines 512 --cap 201 --base 150 > $OUT/print.head.txt || true
grep "^problems" $OUT/print.head.txt || echo "PROBLEM: no head check"
