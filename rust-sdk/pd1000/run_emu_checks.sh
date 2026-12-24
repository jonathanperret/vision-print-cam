#!/bin/bash
# Plays one game in the emulator: a shot (SHUTTER at 6.5 s, once the subject is locked), its development, its receipt (offered at about 11.2 s,
# printed by about 23 s). No more, as this is a sample program: the library is tested in ../devices. Host only: no USB, no camera.
#   (cd ../../emu && cargo build --release -p vpcemu) && ./run_emu_checks.sh
# Output in emu-out/: the log, screenshots, the paper as the emulator draws it.
set -eu
cd "$(dirname "$0")"
mkdir -p emu-out
python3 tools/gen_scene.py busy emu-out/busy.pgm
../../emu/target/release/vpcemu build/pd1000.elf --timer3 --te-ms 16.7 --sensors --dvp --scene emu-out/busy.pgm --adc1 812 --paper-sensor present \
    --key 6.5:SHUTTER:0.2 --key 12:PRINT:0.2 --shot 11.4:emu-out/offer.png --shot 24:emu-out/result.png --paper emu-out/paper.png \
    --seconds 25 -v > emu-out/game.log 2>&1 || true
grep "PD1000: \(shot\|print\)" emu-out/game.log
grep -q "printed 500/500, fed 80" emu-out/game.log || { echo "PROBLEM: no receipt"; tail -5 emu-out/game.log; }
