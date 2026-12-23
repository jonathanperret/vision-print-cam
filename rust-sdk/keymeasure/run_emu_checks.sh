#!/bin/bash
# Plays a patient owner to the keymeasure image in emu-rs, once per wiring model, and checks the table and the verdict it logs.
#   (cd ../../emu-rs && cargo build --release -p vpcemu-rs) && make && ./run_emu_checks.sh      about 30 s
# The wirings are the emulator's guesses (--ladder): this checks the program, not the camera. Output in emu-out/.
set -eu
cd "$(dirname "$0")"
rm -rf emu-out; mkdir -p emu-out
python3 check.py own &
python3 check.py chain &
python3 check.py last &
python3 check.py poweroff &
wait
cat emu-out/*.txt
grep -L "^OK" emu-out/*.txt | sed 's/^/PROBLEM: /'
