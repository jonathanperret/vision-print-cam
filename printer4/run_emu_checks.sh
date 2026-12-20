#!/bin/bash
# Run the printer4 image in the Rust emulator with its bench models (../emu-rs, lab.rs: printer3's plus VPCEMU_ADC1_AT, a thermistor reading that
# changes at a given time, and VPCEMU_HEAD, an INVENTED model of the thermal head that logs every latch and strobe pulse) and check what it
# writes and what reaches the head. Host only: no USB, no camera.
#   (cd ../emu-rs && cargo build --release -p vpcemu-rs) && PATH=$PWD/../.venv/bin:$PATH make && ./run_emu_checks.sh
# Output in emu-out/: per run a log, an aggregated write list, a head log (.head), its check (.head.txt), a screenshot and the emulator's
# paper strip (-paper.png: dot 383 left, first line on top; the darkness curve is invented); writes-report.txt,
# writes-by-pc.txt, disasm-report.txt, phase-trace.txt, and the reconstructed print of the normal run (printer4-zero-printed.png and
# printer4-zero-printed-compare.png, the intended pattern above it).
# The DOOM image's write lists are printer1's (../printer1/emu-out/doom-*.json, made by ../printer1/run_emu_checks.sh).
set -eu
cd "$(dirname "$0")"
mkdir -p emu-out
rm -f emu-out/printer4-*.json emu-out/printer4-*.head emu-out/printer4-*.head.txt
EMU=../emu-rs/target/release/vpcemu-rs    # build: (cd ../emu-rs && cargo build --release -p vpcemu-rs)
export VPCEMU_TIMER3=1
IMAGE="--manifest build/printer4.manifest.json --no-wad"
DOOM_JSON=$(ls ../printer1/emu-out/doom-*.json)
python3 gen_pattern.py

# Start states (VPCEMU_SPR), as printer3's, plus the I2C route and controller as the camera had them (0x8348 = 0b43, 0x9094 = 80:
# logs/printer3-20261220-232831.log):
#   zero        the emulator's own state: every pin an output reading low (PB5 low: a print is refused there, so zero is run with PB5 high)
#   stocklike   PA9 a HIGH output as the stock init leaves it (0x0204ab54), PB5 a high output (0x0204ab0c), bank B and D, 8868 and the
#               clock registers as the sensorid image read them on the camera; PB6 a low output
#   pa9input    stocklike with PA9 an input, pulled up and forced high: the image must make it a low output before PB6
#   pb6high     PB6 reading high: the image must stop before writing anything on the printer side
#   motorhigh   PD0 reading high; motorhighE: PE11 reading high; latchlow: PB5 reading low: every press refused, PB6 never written
#   ones        every pin register 0xffff but PB6's level: PB6 is an input with force-high, so every press is refused
# Paper (VPCEMU_PAPER): present / none / out:T. Thermistor (VPCEMU_ADC1, VPCEMU_ADC1_AT=T:n): 812 as on the camera (band 0).
# expect (check_writes.py): steps:H1,H2,... = one PB6 window per press that runs, with H half-steps (print 48 lines = 192 + feed 80 = 320;
#         DOWN = 640; 0 = PB6 raised, then refused); refuse = PB6 never written; abort = nothing written by printer_stock.c.
# lines (check_head.py): complete lines the head must have received in every window that printed (0 = no pulse at all).
STOCKLIKE="8000=00000280,8004=00000022,8044=0000001e,800c=0000f8f6,804c=0000dbfc,808c=0000a000,810c=0000fffc,838c=0000ffff,8868=0456da2e,8848=01014003,884c=80000001,8850=37010001,8348=00000b43,9094=00000080"
ONES=$(python3 -c "print(','.join('%04x=%08x' % (b + 4 * g, 0xffbf if b + 4 * g == 0x8004 else 0xffff) for b in list(range(0x8000, 0x8340, 0x40)) + [0x8380] for g in range(5)))")

run() {   # name, expect, lines, seconds, then emulator options, then "--", then environment assignments
    local name=$1 expect=$2 lines=$3 seconds=$4; shift 4
    local options=()
    while [ "$1" != "--" ]; do options+=("$1"); shift; done; shift
    env "$@" VPCEMU_WTRACE=/dev/stdout VPCEMU_HEAD=emu-out/"$name".head $EMU doom $IMAGE "${options[@]}" --paper emu-out/"$name"-paper.png --headless --seconds "$seconds" \
        --shot "$(python3 -c "print($seconds - 0.2)")":emu-out/"$name".png --scale 2 -v \
        2> emu-out/"$name".log | python3 check_writes.py aggregate emu-out/"$name".json "$expect"
    python3 check_head.py emu-out/"$name".head --expect-lines "$lines" --png emu-out/"$name"-printed.png > emu-out/"$name".head.txt || true
    grep -E "^vpcemu(-rs)?:" emu-out/"$name".log | cut -c1-160
    grep -E "^  window .* print:|^problems" emu-out/"$name".head.txt | cut -c1-200
}
# PRINT held 1.3 s from 3 s: the job starts 1 s into the hold.
run printer4-zero       steps:512        48 8  --key 3:PRINT:1.3 -- VPCEMU_SPR="8004=00000020" VPCEMU_ADC1=812 VPCEMU_PAPER=present
# PRINT; DOWN 1.1 s after the end of the job = ignored (5 s rule); DOWN (160 lines); PRINT again
run printer4-stocklike  steps:512,640,512 48 24 --key 3:PRINT:1.3 --key 7:DOWN:1.3 --key 12:DOWN:1.3 --key 19:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_PAPER=present
run printer4-pa9input   steps:512        48 8  --key 3:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE,8040=00000200,8080=00000200,81c0=00000200" VPCEMU_ADC1=812 VPCEMU_PAPER=present
# a press shorter than 1 s does nothing; then a DOWN feed
run printer4-short      steps:640        0  9  --key 3:PRINT:0.5 --key 5:DOWN:1.3 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_PAPER=present
run printer4-nopaper    steps:0,0        0  13 --key 3:PRINT:1.3 --key 9:DOWN:1.3 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_PAPER=none
# the paper runs out at 4.5 s of emulated time, during the print that started at about 4.11 s: the print stops at the next half-line check
# (stock 0x0204ae1c), with no feed (stock 0x0204afb4); the counts are the emulator's, deterministic
run printer4-paperout   steps:94         23 8  --key 3:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_PAPER=out:4.5
# thermistor at 400 = stock band 8 (<= 404): refused with the supply on, before any motion
run printer4-hot        steps:0          0  6  --key 3:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=400 VPCEMU_PAPER=present
# thermistor 812, then 740 from 4.5 s (72 counts below the print's start: our stop at 60): stopped after the line during which it changed
run printer4-hotmid     steps:96         24 8  --key 3:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_ADC1_AT=4.5:740 VPCEMU_PAPER=present
# implausible readings (our addition): open (1010) and short (30), refused with the supply on, before any motion
run printer4-thermopen  steps:0          0  6  --key 3:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=1010 VPCEMU_PAPER=present
run printer4-thermshort steps:0          0  6  --key 3:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=30 VPCEMU_PAPER=present
run printer4-pb6high    abort            0  6  --key 3:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE,8004=00000062" VPCEMU_ADC1=812 VPCEMU_PAPER=present
run printer4-motorhigh  refuse           0  6  --key 3:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE,800c=0000f8f7" VPCEMU_ADC1=812 VPCEMU_PAPER=present
run printer4-motorhighE refuse           0  6  --key 3:DOWN:1.3 -- VPCEMU_SPR="$STOCKLIKE,8010=00000800" VPCEMU_ADC1=812 VPCEMU_PAPER=present
run printer4-latchlow   refuse           0  6  --key 3:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE,8004=00000002" VPCEMU_ADC1=812 VPCEMU_PAPER=present
run printer4-ones       refuse           0  6  --key 3:PRINT:1.3 -- VPCEMU_SPR="$ONES" VPCEMU_ADC1=1023 VPCEMU_PAPER=present
# keys and the power-off path: a print, then UP and BACK (one report page each), POWER held from 8 s, released at 12.5 s
run printer4-poweroff   steps:512        48 15 --key 3:PRINT:1.3 --key 6.5:UP:0.3 --key 7.5:BACK:0.3 --key 8:POWER:4.5 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_PAPER=present

python3 check_writes.py list emu-out/printer4-*.json > emu-out/writes-by-pc.txt
python3 check_writes.py phases emu-out/printer4-*.json > emu-out/phase-trace.txt || echo "check_writes.py phases: PROBLEMS, see emu-out/phase-trace.txt"
python3 check_disasm.py -v > emu-out/disasm-report.txt || echo "check_disasm.py: PROBLEMS, see emu-out/disasm-report.txt"
python3 check_writes.py report --image emu-out/printer4-*.json --doom $DOOM_JSON > emu-out/writes-report.txt || echo "check_writes.py: PROBLEMS"
grep '^#' emu-out/phase-trace.txt | grep -v 'intervals' | cut -c1-200
grep -L "^problems: none" emu-out/printer4-*.head.txt | sed 's/^/HEAD CHECK PROBLEMS: /' || true
tail -5 emu-out/writes-report.txt; tail -2 emu-out/disasm-report.txt
