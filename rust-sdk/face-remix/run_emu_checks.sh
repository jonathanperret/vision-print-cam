#!/bin/bash
# One session in the emulator: the two portraits, another kind of mix, and the strip, whose first
# part stops with the head hot after a few lines. PRINT finishes it, and the two others follow at
# once; BACK in the second changes nothing.
# Host only: no USB, no camera. Needs python3 with pillow.
#   (cd ../../emu && cargo build --release -p vpcemu) && ./run_emu_checks.sh
# Output in emu-out/: the log, screenshots, the paper as the emulator draws it.
# VPCEMU: another emulator than this folder's.
set -eu
cd "$(dirname "$0")"
mkdir -p emu-out
python3 tools/scenes.py emu-out
"${VPCEMU:-../../emu/target/release/vpcemu}" build/face-remix.elf \
    --timer3 --te-ms 16.7 --sensors --dvp --adc1 812 --paper-sensor present \
    --scene emu-out/hopper.pgm --selfie-scene emu-out/collins.pgm \
    --shot 2:emu-out/viewfinder.png --key 2.2:SHUTTER:0.2 --key 4.6:SHUTTER:0.2 \
    --shot 6.5:emu-out/review.png --key 6.6:SHUTTER:0.2 --shot 7.4:emu-out/mosaic.png \
    --key 7.5:PRINT:0.2 --adc1-at 12:150 --adc1-at 14:812 --shot 14:emu-out/hot.png \
    --key 19:PRINT:0.2 --key 31:BACK:0.2 \
    --paper emu-out/paper.png --seconds 49 > emu-out/session.log 2>&1 || {
    echo "PROBLEM: the emulator ended with an error"
    tail -5 emu-out/session.log
}
grep "FACE-REMIX" emu-out/session.log
want() {    # WHAT PATTERN
    grep -q "$2" emu-out/session.log || echo "PROBLEM: $1"
}
want "no portrait" "photo 0: Eyes"
want "no selfie" "photo 1: Eyes"
want "no mosaic" "review, Mosaic, 0"
want "the hot head did not stop the print" "part 1, after 0: TooHot"
want "the lines left are not offered" "alert, .*FinishRows"
want "the lines left are not printed" "part 1, after [1-9][0-9]*: Done"
want "no second part" "part 2, after 0: Done"
want "no third part" "part 3, after 0: Done"
want "not the whole strip on the paper" "paper: 1248 dot rows"
