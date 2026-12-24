#!/bin/bash
# Starts the game in the emulator, walks and turns. No more, as this is a sample program: the library is tested in ../devices.
# Host only: no USB, no camera.      (cd ../../emu && cargo build --release -p vpcemu) && ./run_emu_checks.sh
# Output in emu-out/.
set -eu
cd "$(dirname "$0")"
mkdir -p emu-out
../../emu/target/release/vpcemu build/windup.elf --timer3 --key 2:SHUTTER:0.15 --key 3:UP:0.2 --key 4.5:PRINT:0.4 --seconds 13 \
    --shot 1.8:emu-out/title.png --shot 6:emu-out/street.png -v > emu-out/play.log 2>&1 || true
grep "WINDUP:" emu-out/play.log || true
grep -q "WINDUP: .*Play at" emu-out/play.log && grep -q "still running" emu-out/play.log && ! grep "RUST PANIC" emu-out/play.log \
    || { echo "PROBLEM: the game did not start or stopped"; tail -5 emu-out/play.log; }
