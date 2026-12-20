#!/bin/bash
# Run the sensorid image and the DOOM image in the Rust emulator with its bench models (../emu-rs, lab.rs) and compare what they write. Host only: no USB, no camera.
#   (cd ../emu-rs && cargo build --release -p vpcemu-rs) && ./run_emu_checks.sh
# Output in emu-out/: one log and one aggregated write list per run, screenshots, and writes-report.txt.
set -eu
cd "$(dirname "$0")"
mkdir -p emu-out
EMU=../emu-rs/target/release/vpcemu-rs    # build: (cd ../emu-rs && cargo build --release -p vpcemu-rs)
SENSORID="--manifest build/sensorid.manifest.json --no-wad"
DOOM=""                                   # the emulator's defaults: the vision-211646 DOOM build and the E1M1 WAD

# Start states. The real values of most of these registers at launch are not known, so three are tried:
#   zero        the emulator's own state (what tools/lcdprobe.py read from the camera for the screen path, 0 elsewhere)
#   stocklike   what the stock firmware should leave on the sensor side, from its code: selector 0 on with code 0x12, selector 1 on with
#               code 20, reference bits 15:14 (0x8868 = da32), I2C on at divider 143, PD13/PD15 pulled up, PD1 a low output
#   ones        every pin register 0xffff (PB6 level low, or the image stops before the sensor part)
STOCKLIKE="8868=0000da32,800c=0000a000,804c=0000dbfc,808c=0000a000,810c=0000fffc,838c=0000a003,9090=0000008f,9094=00000080"
ONES=$(python3 -c "print(','.join('%04x=%08x' % (b + 4 * g, 0xffbf if b + 4 * g == 0x8004 else 0xffff) for b in range(0x8000, 0x8400, 0x40) for g in range(5)))")

run() {   # name, seconds, image options, then environment assignments
    local name=$1 seconds=$2 image=$3; shift 3
    env "$@" VPCEMU_WTRACE=/dev/stdout $EMU doom $image --headless --seconds "$seconds" --shot "$(python3 -c "print($seconds - 0.2)")":emu-out/"$name".png --scale 2 -v \
        2> emu-out/"$name".log | python3 check_writes.py aggregate emu-out/"$name".json
    grep -E "^vpcemu(-rs)?:" emu-out/"$name".log | cut -c1-160
}
run sensorid-zero      4 "$SENSORID" A=1
run sensorid-stocklike 4 "$SENSORID" VPCEMU_SPR="$STOCKLIKE"
run sensorid-ones      4 "$SENSORID" VPCEMU_SPR="$ONES"
run sensorid-present   4 "$SENSORID" VPCEMU_SPR="$STOCKLIKE" VPCEMU_I2C=dc:fc:3a
run sensorid-pb6high   3 "$SENSORID" VPCEMU_SPR="$STOCKLIKE,8004=00000040"
# power-off path: POWER held from 4.5 s, released at 9 s
env VPCEMU_SPR="$STOCKLIKE" VPCEMU_WTRACE=/dev/stdout $EMU doom $SENSORID --headless --seconds 12 --key 3:UP:0.3 --key 4.5:POWER:4.5 -v \
    2> emu-out/sensorid-poweroff.log | python3 check_writes.py aggregate emu-out/sensorid-poweroff.json
grep -E "^vpcemu(-rs)?:" emu-out/sensorid-poweroff.log | cut -c1-160
run doom-zero      8 "$DOOM" A=1
run doom-stocklike 8 "$DOOM" VPCEMU_SPR="$STOCKLIKE"
run doom-ones      8 "$DOOM" VPCEMU_SPR="$ONES"
# DOOM's power-off path, for the comparison with ours
env VPCEMU_SPR="$STOCKLIKE" VPCEMU_WTRACE=/dev/stdout $EMU doom $DOOM --headless --seconds 14 --key 5:POWER:5 -v \
    2> emu-out/doom-poweroff.log | python3 check_writes.py aggregate emu-out/doom-poweroff.json
grep -E "^vpcemu(-rs)?:" emu-out/doom-poweroff.log | cut -c1-160

python3 check_writes.py list emu-out/sensorid-*.json > emu-out/writes-by-pc.txt
python3 check_disasm.py -v > emu-out/disasm-report.txt || echo "check_disasm.py: PROBLEMS, see emu-out/disasm-report.txt"
python3 check_writes.py report --image emu-out/sensorid-*.json --doom emu-out/doom-*.json > emu-out/writes-report.txt || echo "check_writes.py: PROBLEMS"
tail -5 emu-out/writes-report.txt; tail -2 emu-out/disasm-report.txt
