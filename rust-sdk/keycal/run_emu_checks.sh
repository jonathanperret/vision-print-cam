#!/bin/bash
# Plays an owner to keycal in the emulator, on cameras with other resistors, then drives with the calibration it wrote. Host only: no USB, no camera.
#   (cd ../../emu && cargo build --release -p vpcemu) && cargo build && ./run_emu_checks.sh      Output in emu-out/.
cd "$(dirname "$0")" && mkdir -p emu-out && exec python3 check.py
