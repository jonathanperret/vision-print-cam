#!/bin/bash
# Prints the start of the postcard in the emulator, and drives for a few seconds. No more, as this is a sample program: the library is tested in ../devices.
# Host only: no USB, no camera.      (cd ../../emu && cargo build --release -p vpcemu) && ./run_emu_checks.sh
# Output in emu-out/: the logs, screenshots, the paper as the emulator draws it.
set -eu
cd "$(dirname "$0")"
mkdir -p emu-out
EMU="../../emu/target/release/vpcemu build/drive.elf --timer3 --adc1 812 --paper-sensor present --key 3:M:0.15 --key 3.6:UP:0.15 -v"
$EMU --key 4.3:PRINT:1.5 --seconds 8 --paper emu-out/paper.png > emu-out/card.log 2>&1 &
$EMU --key 4.3:DOWN:0.15 --key 4.8:SHUTTER:0.15 --key 6:UP:0.2 --key 7:UP:0.2 --seconds 10 --shot 9.8:emu-out/drive.png > emu-out/drive.log 2>&1 &
wait
grep "DRIVE: postcard" emu-out/card.log || true
grep -q "paper: [0-9]*[2-9][0-9] dot rows" emu-out/card.log || { echo "PROBLEM: no postcard"; tail -5 emu-out/card.log; }
grep -q "still running" emu-out/drive.log && ! grep "RUST PANIC" emu-out/drive.log || { echo "PROBLEM: the drive stopped"; tail -5 emu-out/drive.log; }
