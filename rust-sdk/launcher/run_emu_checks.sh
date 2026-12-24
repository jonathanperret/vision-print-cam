#!/bin/bash
# Builds the launcher (tools/check_kernel.py runs then), and checks its kernel and its use in the emulator; about a minute. Host only.
#   (cd ../../emu && cargo build --release -p vpcemu) && ./run_emu_checks.sh
set -eu
cd "$(dirname "$0")"
mkdir -p build
LC_ALL=C make > build/make.log 2>&1 || { grep PROBLEM build/make.log || true; tail -20 build/make.log; echo "FAIL: make"; exit 1; }
grep "^kernel: " build/make.log || true
python3 tools/check_fat.py | grep -v "^ok"
python3 tools/check_emu.py
