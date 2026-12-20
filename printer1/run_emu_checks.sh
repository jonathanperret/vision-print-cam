#!/bin/bash
# Run the printer1 image and the DOOM image in the Rust emulator with its bench models (../emu-rs, lab.rs) and compare what they write. Host only: no USB, no camera.
#   make && (cd ../emu-rs && cargo build --release -p vpcemu-rs) && ./run_emu_checks.sh
# Output in emu-out/: one log and one aggregated write list per run, screenshots, writes-report.txt, writes-by-pc.txt, disasm-report.txt.
set -eu
cd "$(dirname "$0")"
mkdir -p emu-out
EMU=../emu-rs/target/release/vpcemu-rs    # build: (cd ../emu-rs && cargo build --release -p vpcemu-rs)
export VPCEMU_TIMER3=1                   # timer 3, as the C emulator copy used before had it in every run
IMAGE="--manifest build/printer1.manifest.json --no-wad"
DOOM=""                                   # the emulator's defaults: the vision-211646 DOOM build and the E1M1 WAD

# Start states (VPCEMU_SPR). What the registers really hold at launch is what the image is meant to find out, so several are tried:
#   zero        the emulator's own state (what tools/lcdprobe.py read from the camera for the screen path, 0 elsewhere): PA9 low
#   stocklike   PA9 a HIGH output as the stock init leaves it (0x0204ab54), PA7 high, bank B and D, 8868 and the clock registers as the
#               sensorid image read them on the camera (logs/sensorid-20261220-212220.log); PB6 a low output
#   pb6high     stocklike with PB6 reading high: the image must stop before writing anything on the printer side
#   ones        every pin register 0xffff except PB6's level: PA9 found as an input, pulled up, forced high and reading high
STOCKLIKE="8000=00000280,8004=00000022,8044=0000001e,800c=0000f8f6,804c=0000dbfc,808c=0000a000,810c=0000fffc,838c=0000ffff,8868=0456da2e,8848=01014003,884c=80000001,8850=37010001"
ONES=$(python3 -c "print(','.join('%04x=%08x' % (b + 4 * g, 0xffbf if b + 4 * g == 0x8004 else 0xffff) for b in list(range(0x8000, 0x8340, 0x40)) + [0x8380] for g in range(5)))")

run() {   # name, seconds, image options, then environment assignments
    local name=$1 seconds=$2 image=$3; shift 3
    env "$@" VPCEMU_WTRACE=/dev/stdout $EMU doom $image --headless --seconds "$seconds" --shot "$(python3 -c "print($seconds - 0.2)")":emu-out/"$name".png --scale 2 -v \
        2> emu-out/"$name".log | python3 check_writes.py aggregate emu-out/"$name".json
    grep -E "^vpcemu(-rs)?:" emu-out/"$name".log | cut -c1-160
}
run printer1-zero      6 "$IMAGE" A=1
run printer1-stocklike 6 "$IMAGE" VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=612
run printer1-ones      6 "$IMAGE" VPCEMU_SPR="$ONES" VPCEMU_ADC1=1023
run printer1-pb6high   4 "$IMAGE" VPCEMU_SPR="$STOCKLIKE,8004=00000062" VPCEMU_ADC1=612
# keys and the power-off path: UP at 4.5 s and DOWN at 5.5 s (one report page each), POWER held from 7 s, released at 11.5 s
env VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=430 VPCEMU_WTRACE=/dev/stdout $EMU doom $IMAGE --headless --seconds 14 --key 4.5:UP:0.3 --key 5.5:DOWN:0.3 --key 7:POWER:4.5 -v \
    2> emu-out/printer1-poweroff.log | python3 check_writes.py aggregate emu-out/printer1-poweroff.json
grep -E "^vpcemu(-rs)?:" emu-out/printer1-poweroff.log | cut -c1-160
run doom-zero      8 "$DOOM" A=1
run doom-stocklike 8 "$DOOM" VPCEMU_SPR="$STOCKLIKE"
run doom-ones      8 "$DOOM" VPCEMU_SPR="$ONES"
# DOOM's power-off path, for the comparison with ours
env VPCEMU_SPR="$STOCKLIKE" VPCEMU_WTRACE=/dev/stdout $EMU doom $DOOM --headless --seconds 14 --key 5:POWER:5 -v \
    2> emu-out/doom-poweroff.log | python3 check_writes.py aggregate emu-out/doom-poweroff.json
grep -E "^vpcemu(-rs)?:" emu-out/doom-poweroff.log | cut -c1-160

python3 check_writes.py list emu-out/printer1-*.json > emu-out/writes-by-pc.txt
python3 check_disasm.py -v > emu-out/disasm-report.txt || echo "check_disasm.py: PROBLEMS, see emu-out/disasm-report.txt"
python3 check_writes.py report --image emu-out/printer1-*.json --doom emu-out/doom-*.json > emu-out/writes-report.txt || echo "check_writes.py: PROBLEMS"
tail -5 emu-out/writes-report.txt; tail -2 emu-out/disasm-report.txt
python3 compare_sensorid.py > emu-out/compare-sensorid.txt
