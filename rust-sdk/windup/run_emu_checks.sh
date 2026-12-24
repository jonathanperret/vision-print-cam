#!/bin/bash
# Two sessions in the emulator: a portrait, then a walk; and a shift left to run down, then its sheet printed. No more, as this is a sample
# program: the library is tested in ../devices. The sensors and the paper are the emulator's invented models.
# Host only: no USB, no camera.      (cd ../../emu && cargo build --release -p vpcemu) && ./run_emu_checks.sh
# Output in emu-out/.
set -eu
cd "$(dirname "$0")"
mkdir -p emu-out
python3 ../pd1000/tools/gen_scene.py busy emu-out/busy.pgm
EMU="../../emu/target/release/vpcemu build/windup.elf --timer3 --te-ms 16.7 --sensors --dvp --scene emu-out/busy.pgm --adc1 812 --paper-sensor present -v"
$EMU --key 2:BACK:0.15 --key 5:SHUTTER:0.15 --key 7:SHUTTER:0.15 --key 8:UP:1.5 --key 9.8:PRINT:0.4 --key 10.5:UP:1 --seconds 18 \
    --shot 4.8:emu-out/finder.png --shot 6.5:emu-out/title.png --shot 11:emu-out/street.png > emu-out/play.log 2>&1 || true &
$EMU --key 1.5:SHUTTER:0.15 --key 94:PRINT:1.4 --seconds 108 --paper emu-out/paper.png > emu-out/sheet.log 2>&1 || true &
wait
for session in play sheet; do
    grep -q "still running" emu-out/$session.log && ! grep "RUST PANIC\|no picture" emu-out/$session.log || { echo "PROBLEM: $session stopped"; tail -5 emu-out/$session.log; }
done
grep "WINDUP: .*Play at" emu-out/play.log || echo "PROBLEM: the game did not start"
grep "WINDUP: sheet Ok(Report { lines: 436, fed: 80" emu-out/sheet.log || echo "PROBLEM: no sheet"
