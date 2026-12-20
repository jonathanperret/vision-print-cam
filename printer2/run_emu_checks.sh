#!/bin/bash
# Run the printer2 image in the Rust emulator with its bench models (../emu-rs, lab.rs: VPCEMU_ADC1, timer 3) and check what it writes.
# Host only: no USB, no camera.
#   make && (cd ../emu-rs && cargo build --release -p vpcemu-rs) && ./run_emu_checks.sh
# Output in emu-out/: one log, one aggregated write list and one screenshot per run, writes-report.txt, writes-by-pc.txt, disasm-report.txt.
# The DOOM image's write lists are printer1's (../printer1/emu-out/doom-*.json, made by ../printer1/run_emu_checks.sh).
set -eu
cd "$(dirname "$0")"
mkdir -p emu-out
EMU=../emu-rs/target/release/vpcemu-rs    # build: (cd ../emu-rs && cargo build --release -p vpcemu-rs)
export VPCEMU_TIMER3=1
IMAGE="--manifest build/printer2.manifest.json --no-wad"
DOOM_JSON=$(ls ../printer1/emu-out/doom-*.json)

# Start states (VPCEMU_SPR), as printer1's:
#   zero        the emulator's own state: every pin an output reading low
#   stocklike   PA9 a HIGH output as the stock init leaves it (0x0204ab54), bank B and D, 8868 and the clock registers as the sensorid
#               image read them on the camera (logs/sensorid-20261220-212220.log); PB6 a low output
#   pa9input    stocklike with PA9 an input, pulled up and forced high: the image must make it a low output before PB6
#   pb6high     stocklike with PB6 reading high: the image must stop before writing anything on the printer side
#   motorhigh   stocklike with PD0 (motor phase) reading high: the window must be refused, PB6 never written
#   ones        every pin register 0xffff but PB6's level: PB6 is an input with force-high, so the window must be refused
STOCKLIKE="8000=00000280,8004=00000022,8044=0000001e,800c=0000f8f6,804c=0000dbfc,808c=0000a000,810c=0000fffc,838c=0000ffff,8868=0456da2e,8848=01014003,884c=80000001,8850=37010001"
ONES=$(python3 -c "print(','.join('%04x=%08x' % (b + 4 * g, 0xffbf if b + 4 * g == 0x8004 else 0xffff) for b in list(range(0x8000, 0x8340, 0x40)) + [0x8380] for g in range(5)))")

run() {   # name, expect (window/refuse/abort), seconds, then emulator options, then "--", then environment assignments
    local name=$1 expect=$2 seconds=$3; shift 3
    local options=()
    while [ "$1" != "--" ]; do options+=("$1"); shift; done; shift
    env "$@" VPCEMU_WTRACE=/dev/stdout $EMU doom $IMAGE "${options[@]}" --headless --seconds "$seconds" \
        --shot "$(python3 -c "print($seconds - 0.2)")":emu-out/"$name".png --scale 2 -v \
        2> emu-out/"$name".log | python3 check_writes.py aggregate emu-out/"$name".json "$expect"
    grep -E "^vpcemu(-rs)?:" emu-out/"$name".log | cut -c1-160
}
# PRINT held 1.3 s from 3 s: the run starts 1 s into the hold
run printer2-zero      window 6   --key 3:PRINT:1.3 -- VPCEMU_ADC1=612
# three presses: the first runs; the second, 2 s after the end of the first, is refused (5 s rule); the third runs again
run printer2-stocklike window 13  --key 3:PRINT:1.3 --key 6:PRINT:1.3 --key 10:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=612
run printer2-pa9input  window 6   --key 3:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE,8040=00000200,8080=00000200,81c0=00000200" VPCEMU_ADC1=612
# a PRINT press shorter than 1 s does nothing
run printer2-short     window 8   --key 3:PRINT:0.5 --key 5:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=430
run printer2-pb6high   abort  6   --key 3:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE,8004=00000062" VPCEMU_ADC1=612
run printer2-motorhigh refuse 6   --key 3:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE,800c=0000f8f7" VPCEMU_ADC1=612
run printer2-ones      refuse 6   --key 3:PRINT:1.3 -- VPCEMU_SPR="$ONES" VPCEMU_ADC1=1023
# keys and the power-off path: a run, then UP and DOWN (one report page each), POWER held from 8 s, released at 12.5 s
run printer2-poweroff  window 15  --key 3:PRINT:1.3 --key 5.5:UP:0.3 --key 6.5:DOWN:0.3 --key 8:POWER:4.5 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=612

python3 check_writes.py list emu-out/printer2-*.json > emu-out/writes-by-pc.txt
python3 check_disasm.py -v > emu-out/disasm-report.txt || echo "check_disasm.py: PROBLEMS, see emu-out/disasm-report.txt"
python3 check_writes.py report --image emu-out/printer2-*.json --doom $DOOM_JSON > emu-out/writes-report.txt || echo "check_writes.py: PROBLEMS"
tail -5 emu-out/writes-report.txt; tail -2 emu-out/disasm-report.txt
