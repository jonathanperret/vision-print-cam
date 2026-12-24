#!/bin/bash
# Plays a patient owner to the keymeasure image in emu, on the wiring the camera has (own), or on the models named (own chain last poweroff), and checks the table and the verdict it logs.
#   (cd ../../emu && cargo build --release -p vpcemu) && cargo build && ./run_emu_checks.sh      about 30 s
# This checks the program, not the camera; own resistors is what the camera turned out to have (test K1). Output in emu-out/.
set -eu
cd "$(dirname "$0")"
rm -rf emu-out; mkdir -p emu-out
for model in "${@:-own}"; do python3 check.py "$model" & done
wait
cat emu-out/*.txt
grep -L "^OK" emu-out/*.txt | sed 's/^/PROBLEM: /'
