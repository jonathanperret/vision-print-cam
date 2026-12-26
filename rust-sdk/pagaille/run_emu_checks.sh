#!/bin/bash
# Prints the start of a diploma in the emulator, and drives for a few seconds. No more, as this is a sample program: the library is tested in ../devices.
# Host only: no USB, no camera.      (cd ../../emu && cargo build --release -p vpcemu) && ./run_emu_checks.sh
# Output in emu-out/: the logs, screenshots, the paper as the emulator draws it.
set -eu
cd "$(dirname "$0")"
mkdir -p emu-out
EMU="../../emu/target/release/vpcemu build/pagaille.elf --timer3 --adc1 812 --paper-sensor present --key 3:M:0.15 --key 4:SHUTTER:0.15 -v"
$EMU --key 12:POWER:0.15 --key 13:PRINT:1.5 --seconds 18 --paper emu-out/paper.png --shot 12.8:emu-out/pause.png > emu-out/diploma.log 2>&1 &
$EMU --key 9.5:UP:1 --key 11:M:0.3 --seconds 14 --shot 11.5:emu-out/race.png > emu-out/race.log 2>&1 &
wait
grep "PAGAILLE: diploma" emu-out/diploma.log || true
grep -q "paper: [0-9]*[2-9][0-9] dot rows" emu-out/diploma.log || { echo "PROBLEM: no diploma"; tail -5 emu-out/diploma.log; }
grep -q "still running" emu-out/race.log && grep -q "Race: .* place" emu-out/race.log && ! grep "RUST PANIC" emu-out/race.log || { echo "PROBLEM: the race stopped"; tail -5 emu-out/race.log; }
