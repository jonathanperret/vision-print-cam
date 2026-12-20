#!/bin/bash
# Run the printer3 image in the Rust emulator with its bench models (../emu-rs, lab.rs: timer 3, VPCEMU_ADC1, VPCEMU_PAPER, a paper
# sensor on PA7 powered by PB6) and check what it writes. Host only: no USB, no camera.
#   (cd ../emu-rs && cargo build --release -p vpcemu-rs) && PATH=$PWD/../.venv/bin:$PATH make && ./run_emu_checks.sh
# Output in emu-out/: one log, one aggregated write list and one screenshot per run, writes-report.txt, writes-by-pc.txt,
# disasm-report.txt, phase-trace.txt (every phase change over time against the stock table).
# The DOOM image's write lists are printer1's (../printer1/emu-out/doom-*.json, made by ../printer1/run_emu_checks.sh).
set -eu
cd "$(dirname "$0")"
mkdir -p emu-out
rm -f emu-out/printer3-*.json
EMU=../emu-rs/target/release/vpcemu-rs    # build: (cd ../emu-rs && cargo build --release -p vpcemu-rs)
export VPCEMU_TIMER3=1
IMAGE="--manifest build/printer3.manifest.json --no-wad"
DOOM_JSON=$(ls ../printer1/emu-out/doom-*.json)

# Start states (VPCEMU_SPR), as printer2's:
#   zero        the emulator's own state: every pin an output reading low
#   stocklike   PA9 a HIGH output as the stock init leaves it (0x0204ab54), bank B and D, 8868 and the clock registers as the sensorid
#               image read them on the camera (logs/sensorid-20261220-212220.log); PB6 a low output
#   pa9input    stocklike with PA9 an input, pulled up and forced high: the image must make it a low output before PB6
#   pb6high     stocklike with PB6 reading high: the image must stop before writing anything on the printer side
#   motorhigh   stocklike with PD0 reading high; motorhighE: PE11 reading high: every feed refused, PB6 never written
#   ones        every pin register 0xffff but PB6's level: PB6 is an input with force-high, so every feed is refused
# Paper (VPCEMU_PAPER): present / none / out:T (paper until T seconds of emulated time).
# expect: feed:H1,H2,... = one PB6 window per press that runs, with H half-steps each (0 = PB6 raised, then refused: no paper or too hot);
#         refuse = PB6 never written; abort = nothing written by printer_stock.c.
STOCKLIKE="8000=00000280,8004=00000022,8044=0000001e,800c=0000f8f6,804c=0000dbfc,808c=0000a000,810c=0000fffc,838c=0000ffff,8868=0456da2e,8848=01014003,884c=80000001,8850=37010001"
ONES=$(python3 -c "print(','.join('%04x=%08x' % (b + 4 * g, 0xffbf if b + 4 * g == 0x8004 else 0xffff) for b in list(range(0x8000, 0x8340, 0x40)) + [0x8380] for g in range(5)))")

run() {   # name, expect, seconds, then emulator options, then "--", then environment assignments
    local name=$1 expect=$2 seconds=$3; shift 3
    local options=()
    while [ "$1" != "--" ]; do options+=("$1"); shift; done; shift
    env "$@" VPCEMU_WTRACE=/dev/stdout $EMU doom $IMAGE "${options[@]}" --headless --seconds "$seconds" \
        --shot "$(python3 -c "print($seconds - 0.2)")":emu-out/"$name".png --scale 2 -v \
        2> emu-out/"$name".log | python3 check_writes.py aggregate emu-out/"$name".json "$expect"
    grep -E "^vpcemu(-rs)?:" emu-out/"$name".log | cut -c1-160
}
# PRINT held 1.3 s from 3 s: the feed starts 1 s into the hold. 24 lines = 96 half-steps, 160 lines = 640.
run printer3-zero       feed:96          6  --key 3:PRINT:1.3 -- VPCEMU_ADC1=612 VPCEMU_PAPER=present
# four presses: PRINT (24 lines); DOWN 2 s after the end of the first = ignored (5 s rule); DOWN (160 lines); PRINT (24 lines, continuing the table)
run printer3-stocklike  feed:96,640,96   22 --key 3:PRINT:1.3 --key 6:DOWN:1.3 --key 10:DOWN:1.3 --key 17:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=612 VPCEMU_PAPER=present
run printer3-pa9input   feed:96          6  --key 3:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE,8040=00000200,8080=00000200,81c0=00000200" VPCEMU_ADC1=612 VPCEMU_PAPER=present
# a press shorter than 1 s does nothing (the key ladder reads one key at a time, so two keys at once cannot be emulated); then a DOWN feed
run printer3-short      feed:640         9  --key 3:PRINT:0.5 --key 5:DOWN:1.3 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=430 VPCEMU_PAPER=present
run printer3-nopaper    feed:0,0         13 --key 3:PRINT:1.3 --key 9:DOWN:1.3 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=612 VPCEMU_PAPER=none
# the paper runs out at 4.5 s of emulated time, during a DOWN feed that started at 4.05 s: the feed stops after the first line whose read sees
# no paper (the count is the emulator's, deterministic)
run printer3-paperout   feed:164         8  --key 3:DOWN:1.3 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=612 VPCEMU_PAPER=out:4.5
# thermistor at 400 = stock band 8 (<= 404): refused with the supply on, before any motion
run printer3-hot        feed:0           6  --key 3:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=400 VPCEMU_PAPER=present
run printer3-pb6high    abort            6  --key 3:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE,8004=00000062" VPCEMU_ADC1=612 VPCEMU_PAPER=present
run printer3-motorhigh  refuse           6  --key 3:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE,800c=0000f8f7" VPCEMU_ADC1=612 VPCEMU_PAPER=present
run printer3-motorhighE refuse           6  --key 3:DOWN:1.3 -- VPCEMU_SPR="$STOCKLIKE,8010=00000800" VPCEMU_ADC1=612 VPCEMU_PAPER=present
run printer3-ones       refuse           6  --key 3:PRINT:1.3 -- VPCEMU_SPR="$ONES" VPCEMU_ADC1=1023 VPCEMU_PAPER=present
# keys and the power-off path: a feed, then UP and BACK (one report page each), POWER held from 8 s, released at 12.5 s
run printer3-poweroff   feed:96          15 --key 3:PRINT:1.3 --key 5.5:UP:0.3 --key 6.5:BACK:0.3 --key 8:POWER:4.5 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=612 VPCEMU_PAPER=present

python3 check_writes.py list emu-out/printer3-*.json > emu-out/writes-by-pc.txt
python3 check_writes.py phases emu-out/printer3-*.json > emu-out/phase-trace.txt || echo "check_writes.py phases: PROBLEMS, see emu-out/phase-trace.txt"
python3 check_disasm.py -v > emu-out/disasm-report.txt || echo "check_disasm.py: PROBLEMS, see emu-out/disasm-report.txt"
python3 check_writes.py report --image emu-out/printer3-*.json --doom $DOOM_JSON > emu-out/writes-report.txt || echo "check_writes.py: PROBLEMS"
grep '^#' emu-out/phase-trace.txt | grep -v 'intervals' | cut -c1-200
tail -5 emu-out/writes-report.txt; tail -2 emu-out/disasm-report.txt
