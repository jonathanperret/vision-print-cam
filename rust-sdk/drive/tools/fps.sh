#!/bin/bash
# Frame rates over a scripted drive in the emulator.   tools/fps.sh [SECONDS] [emulator options...]
cd "$(dirname "$0")/.."; mkdir -p emu-out; T=${1:-40}; shift
../../emu-rs/target/release/vpcemu-rs run build/drive.manifest.json --seconds "$T" --key 3:DOWN:0.15 --key 4:SHUTTER:0.15 --key 5:UP:0.15 --key 6:SHUTTER:0.15 --key 7:DOWN:0.2 --key 8:DOWN:0.2 "$@" 2>&1 | grep -E "fps|panic|not ready|postcard|power" | cut -c1-300
