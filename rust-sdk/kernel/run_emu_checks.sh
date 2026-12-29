#!/bin/bash
# Builds the camera application (vpc checks the kernel it carries then), and checks the kernel and its use in the emulator; about a minute. Host only.
#   (cd ../../emu && cargo build --release -p vpcemu) && ./run_emu_checks.sh
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p build
../../tools/vpc/target/release/vpc build camera > build/build.log 2>&1 || { tail -30 build/build.log; echo "FAIL: build"; exit 1; }
python3 tools/check_fat.py | grep -v "^ok"
python3 tools/check_emu.py
