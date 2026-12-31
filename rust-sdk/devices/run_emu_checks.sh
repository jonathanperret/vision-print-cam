#!/bin/bash
# Uses the devices image in the emulator as a person would, in several sessions at once; then the test programs media and drivers; about a minute. Host only: no real USB, no camera.
#   (cd ../../emu && cargo build --release -p vpcemu) && ./run_emu_checks.sh
#   camera    from pins the stock firmware has not set up, as in a start from the flash: card listed, a photo saved with each lens, paper fed,
#             a photo printed until the paper runs out, power off
#   hot       an unformatted card, left alone; a print stopped when the head gets hot, the next one refused
#   paperout  a page of 20 lines, whole; a second one refused, the paper out (it runs out during a print in `camera`)
#   webcam    pictures (apx's JPEG encoder) and the microphone's sound, to the emulator's computer
#   usb       the card as a USB disk for the emulator's computer (emu --usb): read, written, ejected; the debug link before and after
#   media     build/media.elf (src/media.rs): every test JPEG decoded to the screen and the page and compared with
#             Pillow (tools/check_media.py), AVI files played, photos encoded, one printed, sound recorded, a film of two pieces recorded and
#             played; in a session of its own a film on a nearly full card
#   rows      build/rows.elf (src/rows.rs): lines made one by one (apx's print-rows). A print longer in time than a page may be, each
#             line late: every pulse as it should be, none longer; a head that warms up, then gets too hot, in a job of
#             more lines than a photo; a line that never ends: the watchdog (tools/check_rows.py)
#   drivers   build/drivers.elf (src/drivers.rs): memory routines, screen, speaker, and the card's sectors read and written at random, on a card taken out at
#             the end, and on one that is old, slow and fails a transfer in 50 (tools/check_drivers.py)
# The sensors, the paper and the card are the emulator's invented models. Output in emu-out/. A new case goes into one of the sessions.
set -eu
cd "$(dirname "$0")"
rm -rf emu-out; mkdir -p emu-out
ROOT=../..
# the screen's colour conversion and the sounds' mixing, against the plain way of doing them, on the computer
for part in nv21 voice; do
    rustc --edition 2024 --test -O ../apx/src/$part.rs -o emu-out/$part 2> emu-out/$part.txt && emu-out/$part >> emu-out/$part.txt 2>&1 && echo "$part: as expected" \
        || { echo "PROBLEM: $part"; tail -5 emu-out/$part.txt; }
done
PAGE=$($ROOT/tools/vpc/target/release/vpc symbol devices printer4PAGE)
python3 ../pd1000/tools/gen_scene.py busy emu-out/busy.pgm
python3 -c "import sys; sys.stdout.buffer.write(bytes((i*7+i//251)&255 for i in range(5000)))" > emu-out/hello.txt
python3 $ROOT/emu/tools/mkfat32.py emu-out/card.img HELLO.TXT=emu-out/hello.txt PHOTOS/IMG0041.BMP=@x PHOTOS/NOTES.TXT=@y > /dev/null
head -c 67108864 /dev/zero > emu-out/card-blank.img
EMU="$ROOT/emu/target/release/vpcemu build/devices.elf --timer3 --te-ms 16.7 --sensors --dvp --scene emu-out/busy.pgm --adc1 812 -v"

VPCEMU_HEAD=emu-out/camera.head $EMU --paper-sensor out:20.5 --sd emu-out/card.img --sd-out emu-out/card-after.img --key 4:BACK:0.2 --key 5.2:BACK:0.2 \
    --key 6.8:SHUTTER:0.2 --key 9.3:M:0.2 --key 11.5:SHUTTER:0.2 --key 14.1:M:0.2 --key 16.4:DOWN:0.2 --key 18:PRINT:0.2 --key 21.2:POWER:3.8 --seconds 27 \
    --shot 5:emu-out/info.png --shot 9:emu-out/live.png --dump "$PAGE:30000:emu-out/photo-page.raw" --paper emu-out/photo-paper.png > emu-out/camera.log 2>&1 || true &
$EMU --paper-sensor present --sd emu-out/card-blank.img --sd-out emu-out/card-blank-after.img --key 4:SHUTTER:0.2 --key 7:PRINT:0.2 \
    --key 12:PRINT:0.2 --adc1-at 9.7:400 --seconds 13 > emu-out/hot.log 2>&1 || true &
$EMU --paper-sensor out:7 --key 4:UP:0.2 --key 7.5:UP:0.2 --seconds 9 --paper emu-out/page-paper.png > emu-out/paperout.log 2>&1 || true &
cp emu-out/card.img emu-out/card-usb.img
$EMU --sd emu-out/card-usb.img --usb emu-out/usb --key 4:BACK:0.2 --key 6:SHUTTER:0.2 --seconds 8 > emu-out/usb.log 2>&1 || true &
cp emu-out/card.img emu-out/card-webcam.img
$EMU --sd emu-out/card-webcam.img --usb emu-out/webcam --key 4:BACK:0.2 --key 6:PRINT:0.2 --key 6.55:UP:1 --key 7.65:UP:0.1 \
    --seconds 11 > emu-out/webcam.log 2>&1 || true &
# the webcam with the way in over endpoint 0 asked in the middle of video frames (jt5295's usb/debug.rs)
cp emu-out/card.img emu-out/card-webcam-leave.img
$EMU --sd emu-out/card-webcam-leave.img --usb emu-out/webcam-leave --usb-reader --usb-leave 6.75:vendor \
    --key 4:BACK:0.2 --key 6:PRINT:0.2 --seconds 11 > emu-out/webcam-leave.log 2>&1 || true &
$ROOT/tools/vpc/target/release/vpc build media drivers rows > emu-out/media-make.txt 2>&1 || { echo "PROBLEM: media, drivers or rows does not build"; tail -20 emu-out/media-make.txt; }
DRIVERS_EMU="$ROOT/emu/target/release/vpcemu build/drivers.elf --te-ms 16.7 --seconds 20 --sd emu-out/card.img"
$DRIVERS_EMU --sd-out emu-out/drivers-after.img --sd-eject 6.8 --wav emu-out/drivers.wav > emu-out/drivers.log 2>&1 || true &
$DRIVERS_EMU --sd-out emu-out/drivers-bad-after.img --sd-old 1 --sd-busy 300 --sd-fail 50 > emu-out/drivers-bad.log 2>&1 || true &
ROWS_EMU="$ROOT/emu/target/release/vpcemu build/rows.elf --adc1 812 --paper-sensor present"
$ROWS_EMU --long-print --key 2:SHUTTER:0.2 --seconds 24 --head-log emu-out/rows.head > emu-out/rows.log 2>&1 || true &
$ROWS_EMU --adc1-at 3:500 --adc1-at 3.5:812 --adc1-at 4:400 --adc1-at 4.5:812 --key 2:PRINT:0.2 --key 5:BACK:0.2 \
    --seconds 7 --head-log emu-out/rows-hot.head > emu-out/rows-hot.log 2>&1 || true &
MEDIA_EMU="$ROOT/emu/target/release/vpcemu build/media.elf --timer3 --te-ms 16.7 --sensors --dvp --scene emu-out/busy.pgm --adc1 812"
python3 $ROOT/emu/tools/mkfat32.py emu-out/media.img $(python3 tools/check_media.py make emu-out) > /dev/null
$MEDIA_EMU -v --dvp-ms 83 --paper-sensor out:26.7 --sd emu-out/media.img --sd-out emu-out/media-after.img --key 1.8:BACK:0.2 --key 22.6:SHUTTER:0.2 --key 23.4:UP:0.2 \
    --key 24.2:PRINT:0.2 --key 27.3:M:0.2 --key 32.3:POWER:0.2 --seconds 42.8 > emu-out/media.log 2>&1 || true &
head -c 64200000 /dev/zero > emu-out/fill.bin
python3 $ROOT/emu/tools/mkfat32.py emu-out/full.img FILL.BIN=emu-out/fill.bin > /dev/null
$MEDIA_EMU --sd emu-out/full.img --sd-out emu-out/full-after.img --key 1.8:POWER:0.2 --seconds 4 > emu-out/full.log 2>&1 || true &
$MEDIA_EMU --dvp-ms 83 --sd emu-out/media.img --sd-out emu-out/stall-after.img --sd-stall 347 --key 3:POWER:0.2 --seconds 13 > emu-out/stall.log 2>&1 || true &
wait

expect() {   # session, then what its log must say, in this order
    local session=$1 text at=0 found; shift
    for text in "$@"; do
        found=$(tail -n +$((at + 1)) emu-out/"$session".log | grep -n -m1 -- "$text" | cut -d: -f1) || true
        if [ -z "$found" ]; then echo "PROBLEM: $session: no \"$text\"$([ $at = 0 ] || echo " after line $at of its log")"; return; fi
        at=$((at + found))
    done
    ! grep "RUST PANIC" emu-out/"$session".log | sed 's/^/PROBLEM: /' | grep . || return 0
    echo "$session: as expected"
}
expect camera 'printer Ok("ready")' 'saved /PHOTOS/IMG0042.BMP' 'devices: M' 'saved /PHOTOS/IMG0043.BMP' 'devices: M' 'job Ok(Report { lines: 0, fed: 80,' \
    'NoPaper after Report { lines: [1-9]' 'job Err(NoPaper)' 'apx: power off' 'power-off sequence sent'
expect hot 'not saved: not formatted' 'TooHot after Report { lines: [1-9]' 'TooHot after Report { lines: 0, .*pulses: 0,'
expect paperout 'CameraRunning' 'job Ok(Report { lines: 20, fed: 80,' 'NoPaper after Report { lines: 0, .*pulses: 0,'
expect usb 'debug link: .*status 0' 'device 1908:3318' 'disk ready' 'wrote 8 blocks and read them back: same' 'devices: disk Ejected' \
    '0 errors; card again: Ok(true)' 'debug link: .*status 0'
expect webcam-leave 'vendor request INFO' 'frame 640x480 of' 'to its loader, in the middle of the video' 'vendor request BOOTROM: status 0' \
    'jumped to the BootROM loader'
expect webcam 'product "JT5295 SDK Camera"' 'frame 640x480 of' 'video closed in the middle of a frame' \
    'frame 320x240 of' 'video closed in the middle of a frame' 'frame 640x480 of' 'microphone: [0-9]* samples, peak [1-9][0-9][0-9]' \
    'devices: webcam over' 'USB host: 9 video frames'
# UP held 1 s with the band hidden only shows it, the next press is one step
[ "$(grep -o 'apx: exposure: .* chosen' emu-out/webcam.log)" = 'apx: exposure: fixed 16 ms chosen' ] || echo "PROBLEM: webcam: exposure keys"

# the printed photo: what the head got is the page in memory, and the page is what a model written from the stock code apart from photo.rs gives
python3 ../apx/tools/check_head.py emu-out/camera.head --buffer emu-out/photo-page.raw --lines 512 --least-lines 24 > emu-out/camera.head.txt || true
grep "^problems" emu-out/camera.head.txt || echo "PROBLEM: no head check"
python3 ../apx/tools/photo_tools.py model emu-out/busy.pgm emu-out/photo-model.raw > /dev/null
python3 ../apx/tools/photo_tools.py compare emu-out/photo-page.raw emu-out/photo-model.raw | sed 's/ 0 differ/ same/; s/^.* differ$/PROBLEMS: &/'
python3 tools/check_cards.py
expect rows 'Err(Empty), Err(TooManyLines)' 'rows: Ok(Report { lines: 54, fed: 80, .*pulses: 3456, .*heated: 324[0-9]*,'
expect rows-hot 'Err(TooHot); made to heat' 'watchdog expired'
python3 tools/check_rows.py buffer emu-out/rows.raw
python3 ../apx/tools/check_head.py emu-out/rows.head --buffer emu-out/rows.raw --lines 54 --expect-lines 54 \
    > emu-out/rows.head.txt || true
grep "^problems" emu-out/rows.head.txt || echo "PROBLEM: no head check"
python3 tools/check_rows.py warm emu-out/rows-hot.head 3 3.5
! grep -m1 "^X" emu-out/rows-hot.head || echo "PROBLEM: rows-hot: the head model objects"
expect drivers 'memory good' 'screen good: 6 pictures, 0 timeouts' 'speaker good' 'card good' 'taken out: Io, 0 sectors; then Err(NoCard), Err(NoCard), Err(NoCard)' \
    'file left open: Err(NoCard)' 'drivers: done' 'jumped to the BootROM loader'
expect drivers-bad 'not written: ' 'ready again' 'card good' 'file left open: Ok' 'drivers: done' 'jumped to the BootROM loader'
python3 tools/check_drivers.py || echo "PROBLEM: drivers"
python3 tools/check_media.py results emu-out || echo "PROBLEM: media"
