#!/bin/bash
# The program in the emulator, on invented scenes (tools/gen_scenes.py). Host only: no USB, no camera.
#   (cd ../../emu && cargo build --release -p vpcemu) && ./run_emu_checks.sh
#   shots   a sweep of 3 shots to the right, the preview, a style, a zoom, the other language
#   print   2 shots downwards, printed whole
#   out     the same, the paper out after 2 s of it: the alert, and all of it again on another roll
# What the core computes is compared elsewhere (README.md). Output in emu-out/.
set -euo pipefail
cd "$(dirname "$0")"
rm -rf emu-out/across emu-out/down
mkdir -p emu-out/across emu-out/down
python3 tools/gen_scenes.py emu-out/across 3
python3 tools/gen_scenes.py emu-out/down 2 down
EMU="../../emu/target/release/vpcemu build/panorama.elf --timer3 --te-ms 16.7 --sensors --dvp"
EMU+=" --adc1 812 --long-print -v"
A=emu-out/across D=emu-out/down
# what the runs are asked for says whether they went well, not the emulator's status
$EMU --paper-sensor present --scene $A/pan-0.pgm --key 3:SHUTTER:0.15 --scene-at 4:$A/half-0.pgm \
    --scene-at 5.5:$A/pan-1.pgm --key 7:SHUTTER:0.15 --scene-at 7.5:$A/pan-2.pgm \
    --key 9:SHUTTER:0.15 --key 10:PRINT:0.15 --key 12.5:SHUTTER:0.15 --key 13.5:DOWN:0.15 \
    --key 14.5:M:0.15 --seconds 15.5 --shot 5:emu-out/sweep.png --shot 6.8:emu-out/held.png \
    --shot 12:emu-out/preview.png --shot 15:emu-out/zoom.png > emu-out/shots.log 2>&1 || true &
DOWN="--scene $D/pan-0.pgm --key 2:DOWN:0.15 --key 3:SHUTTER:0.15 --scene-at 4:$D/pan-1.pgm
    --key 5.5:SHUTTER:0.15 --key 6.5:PRINT:0.15 --key 8.5:PRINT:0.15"
$EMU --paper-sensor present $DOWN --seconds 21 --paper emu-out/paper.png \
    --shot 20.8:emu-out/printed.png --head-log emu-out/print.head > emu-out/print.log 2>&1 || true &
$EMU --paper-sensor out:11 $DOWN --seconds 14 --shot 13:emu-out/out.png \
    --head-log emu-out/out.head > emu-out/out.log 2>&1 || true &
wait
expect() {      # RUN TEXT...: each is in its log
    local run=$1 text; shift
    ! grep -a "PANIC\|no printer\|refused:" "emu-out/$run.log" || echo "PROBLEM: $run"
    for text in "$@"; do
        grep -aq -- "$text" "emu-out/$run.log" || echo "PROBLEM: $run: no \"$text\""
    done
}
expect shots 'held 2' 'held 3' 'kept 3' 'preview 3 views' 'preset 17 zoom 1' 'preset 18 zoom 1' 'fr 0'
expect print 'kept 2' 'preview 2 views' 'print Ok' 'fed: 80'
expect out 'print Err(NoPaper)' 'alert Driver NewRoll'
! grep -a "alert" emu-out/print.log || echo "PROBLEM: print: an alert"
! grep -m1 "^X" emu-out/print.head emu-out/out.head || echo "PROBLEM: the head model objects"
grep -ah "PANORAMA .*\(fps\|preview\|print\|alert\)" emu-out/{shots,print,out}.log | cut -c1-220
