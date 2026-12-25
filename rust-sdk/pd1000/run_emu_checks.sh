#!/bin/bash
# Plays one game in the emulator: a shot (SHUTTER at 5 s, a presence being held), its analysis (from about 9 s), its receipt (PRINT at 11 s,
# done by about 30 s). No more, as this is a sample program: the library is tested in ../devices. Host only: no USB, no camera.
#   (cd ../../emu && cargo build --release -p vpcemu) && ./run_emu_checks.sh
# Output in emu-out/: the log, screenshots, the paper as the emulator draws it.
set -eu
cd "$(dirname "$0")"
mkdir -p emu-out
python3 tools/gen_scene.py busy emu-out/busy.pgm
../../emu/target/release/vpcemu build/pd1000.elf --timer3 --te-ms 16.7 --sensors --dvp --scene emu-out/busy.pgm --adc1 812 --paper-sensor present \
    --shot 4:emu-out/viewfinder.png --key 5:SHUTTER:0.2 --shot 7.5:emu-out/developing.png --shot 10.5:emu-out/analysis.png --key 11:PRINT:0.2 --shot 29.6:emu-out/result.png --paper emu-out/paper.png \
    --seconds 31 -v > emu-out/game.log 2>&1 || true
grep "PD1000: \(shot\|print\)" emu-out/game.log
grep -q "printed 736/736, fed 80" emu-out/game.log || { echo "PROBLEM: no receipt"; tail -5 emu-out/game.log; }
