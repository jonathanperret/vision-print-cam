#!/bin/bash
# A program started with nothing before it but the BootROM and the flash's bootstrap (re/cold-start.md), in the emulator; half a minute.
#   (cd ../../emu && cargo build --release -p vpcemu) && cargo vpc build camera && ./run_cold_checks.sh
#   cold   the camera application from a flash image: a photo, a photo printed, a film, off with POWER. The on-chip RAM and the RAM hold noise,
#          the clock gates are closed.
#   ram    the same from RAM, as after the stock firmware: the same pictures on the screen, and no set-up
#   alarm  switched on by the clock's alarm, no key held: the power chip is told to keep the camera on within a millisecond, the alarm is
#          noticed, and its settings are still there
#   handed the same news from the flash's starter, in r7 and r8, the chip itself no longer saying so
#   stock  launched from the running stock firmware, whose code is still in the instruction cache: none of it runs
#   leave  the camera application from the flash image, sent to the BootROM's USB loader by a computer: the loader gets the BootROM's own
#          stack, in the on-chip RAM, not the bootstrap's in the RAM chip (the loader did not come up on the camera, 2026-12-25)
#   dark, dark-key, dark-plug   turned off with the USB cable in, where the supply stays (invented): dark and nothing more; POWER pressed again;
#          the cable out and in again. The last two restart the camera
#   early  the live preview, which asks the sensor at once: it has to wait for the supply
set -eu
cd "$(dirname "$0")"
rm -rf emu-out; mkdir -p emu-out
ROOT=../..
EMU="$ROOT/emu/target/release/vpcemu"
[ -f ../preview-rs/build/previewr.elf ] || (cd $ROOT && cargo vpc build previewr)
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-cold.img > /dev/null
cp emu-out/card-cold.img emu-out/card-ram.img
cp emu-out/card-cold.img emu-out/card-leave.img
python3 $ROOT/emu/tools/mkcoldboot.py ../camera-app/build/camera.elf emu-out/camera.bin > /dev/null
python3 $ROOT/emu/tools/mkcoldboot.py ../preview-rs/build/previewr.elf emu-out/preview.bin > /dev/null
python3 $ROOT/emu/tools/mkcoldboot.py ../preview-rs/build/previewr.elf emu-out/handed.bin 2 > /dev/null
COLD=(--guard-boot --sram-noise --spr 8840=ffffffff,8844=ffffffff,8848=ffffffff)
BENCH=(--te-ms 19.04 --timer3 --sensors --dvp --dvp-ms 83 --adc1 812 --paper-sensor present)
KEYS=(--key 3:SHUTTER:0.2 --key 5:SHUTTER:0.2 --key 7:PRINT:0.2 --key 9:SHUTTER:0.2 --key 28:BACK:0.2 --key 28.6:DOWN:0.1 --key 29.1:SHUTTER:0.2
    --key 31:SHUTTER:0.2 --key 35:SHUTTER:0.2 --key 36:BACK:0.2 --key 37:POWER:3.5 --seconds 43)
for run in cold ram; do
    [ $run = cold ] && start=(--flash emu-out/camera.bin "${COLD[@]}") || start=(../camera-app/build/camera.elf --spr 88e0=240) # no cable, as in the other
    $EMU "${start[@]}" "${BENCH[@]}" "${KEYS[@]}" --sd emu-out/card-$run.img --shot 2.5:emu-out/$run-menu.png --shot 6:emu-out/$run-photo.png \
        --shot 34:emu-out/$run-film.png > emu-out/$run.log 2>&1 < /dev/null || true &
done
$EMU --flash emu-out/camera.bin "${COLD[@]}" "${BENCH[@]}" --sd emu-out/card-leave.img --usb emu-out/leave --usb-reader --usb-leave 4:vendor --seconds 6 \
    > emu-out/leave.log 2>&1 < /dev/null || true &
$EMU --flash emu-out/preview.bin "${COLD[@]}" "${BENCH[@]}" --seconds 4 > emu-out/early.log 2>&1 < /dev/null || true &
$EMU --flash emu-out/preview.bin "${COLD[@]}" "${BENCH[@]}" --alarm-wake --wtrace emu-out/alarm.writes --seconds 2 > emu-out/alarm.log 2>&1 < /dev/null || true &
$EMU --flash emu-out/handed.bin "${COLD[@]}" "${BENCH[@]}" --seconds 1 > emu-out/handed.log 2>&1 < /dev/null || true &
$EMU ../camera-app/build/camera.elf --after-stock 3 "${BENCH[@]}" --seconds 2 --shot 1.9:emu-out/stock.png > emu-out/stock.log 2>&1 < /dev/null || true &
OFF=(../camera-app/build/camera.elf "${BENCH[@]}" --key 1.5:POWER:3.5)
$EMU "${OFF[@]}" --cable 1000 --seconds 14 > emu-out/dark.log 2>&1 < /dev/null || true &
$EMU "${OFF[@]}" --cable 1000 --key 9:POWER:0.3 --seconds 14 > emu-out/dark-key.log 2>&1 < /dev/null || true &
$EMU "${OFF[@]}" --cable 8,10 --seconds 14 > emu-out/dark-plug.log 2>&1 < /dev/null || true &
wait
if grep -aE 'OLD CODE|OLD DATA|EXCEPTION' emu-out/stock.log; then echo 'PROBLEM: stock: the caches were not put in order'; fi
expect() {   # session, then what its log must say, in this order
    local session=$1 text at=0 found; shift
    for text in "$@"; do
        found=$(tail -n +$((at + 1)) emu-out/"$session".log | grep -n -m1 -- "$text" | cut -d: -f1) || true
        if [ -z "$found" ]; then echo "PROBLEM: $session: no \"$text\"$([ $at = 0 ] || echo " after line $at of its log")"; return; fi
        at=$((at + found))
    done
    ! grep -E "RUST PANIC|no answer|refused" emu-out/"$session".log | sed "s/^/PROBLEM: $session: /" | grep . || return 0
    echo "$session: as expected"
}
app=('lens Front' 'PHO00001.JPG written' 'print Ok(Report { lines: 512' 'MOV0000[0-9].AVI: [0-9]* frames' 'apx: power off' 'power-off sequence sent')
expect cold 'cold start: supplies were off, chip not set up, alarm not pending' "${app[@]}"
expect ram "${app[@]}"
! grep 'cold start' emu-out/ram.log | sed 's/^/PROBLEM: ram: /' | grep . || true
expect stock 'launched from the running firmware' 'backlight ON'
# not `expect`: the computer's own log has "refused" for what a read-only disk refuses
if ! grep -q 'usb: leaving, Loader' emu-out/leave.log; then echo 'PROBLEM: leave: the computer did not send the camera to its loader'
elif grep 'BootROM loader entered' emu-out/leave.log | grep -q PROBLEM || ! grep -q 'BootROM loader entered, stack 00004' emu-out/leave.log; then
    echo "PROBLEM: leave: $(grep 'BootROM loader entered' emu-out/leave.log || echo 'the loader was not entered')"
elif grep -E 'RUST PANIC|EXCEPTION' emu-out/leave.log | sed 's/^/PROBLEM: leave: /' | grep .; then :
else echo 'leave: as expected'; fi
expect dark 'apx: power off' 'the supply stays' 'emulated seconds.*still running'
! grep -E 'backlight ON.*|watchdog' emu-out/dark.log | tail -n +2 | sed 's/^/PROBLEM: dark: /' | grep . || true
expect dark-key 'apx: power off' 'the supply stays' '^\[emu *9\.[0-9]*s.*immediate reset'
expect dark-plug 'apx: power off' 'the supply stays' '^\[emu *8\..*main power domain released' '^\[emu *10\.[0-9]*s.*immediate reset'
expect early 'cold start' '[1-9][0-9]* frames sent'
expect alarm 'cold start: supplies were off, chip not set up, alarm pending'
expect handed 'cold start: .*alarm pending'
python3 tools/alarm.py emu-out/alarm.writes || true
for shot in menu photo film; do
    cmp -s emu-out/cold-$shot.png emu-out/ram-$shot.png || echo "PROBLEM: $shot: another picture from a cold start than from RAM"
done
