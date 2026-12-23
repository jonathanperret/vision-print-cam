#!/bin/bash
# Run the preview image and the DOOM image in the Rust emulator with its bench models (../../emu-rs, lab.rs) and compare what they write. Host only: no USB, no camera.
#   (cd ../../emu-rs && cargo build --release -p vpcemu-rs) && ./run_emu_checks.sh
# Output in emu-out/: one log and one aggregated write list per run, screenshots, writes-report.txt, writes-by-pc.txt, disasm-report.txt,
# sensor-table-report.txt, and the frame fetch_frame.py reads back out of the emulator's memory.
# The sensors and the capture block are INVENTED models (../../emu-rs/core/src/lab.rs): they exercise the image's code.
set -eu
cd "$(dirname "$0")"
mkdir -p emu-out
EMU=../../emu-rs/target/release/vpcemu-rs    # build: (cd ../../emu-rs && cargo build --release -p vpcemu-rs)
# the panel's tearing-effect line every 16.7 ms (INVENTED, lab.rs), on in every run as it was in the C emulator copy used before
export VPCEMU_TE_MS=16.7
PREVIEW="--manifest build/preview.manifest.json --no-wad"
DOOM=""                                   # the emulator's defaults: the vision-211646 DOOM build and the E1M1 WAD

# Start states, as in sensorid/run_emu_checks.sh (zero; what the stock firmware should leave; every pin register 0xffff with PB6 low),
# plus "real": the values sensorid read on the camera when it started (../../logs/sensorid-20261220-212220.log).
STOCKLIKE="8868=0000da32,800c=0000a000,804c=0000dbfc,808c=0000a000,810c=0000fffc,838c=0000a003,9090=0000008f,9094=00000080"
REAL="8868=0456da2e,8850=37010001,8848=01014003,884c=80000001,9090=0000008f,9094=00000080,800c=0000f8f4,804c=0000dbfc,808c=0000a000,810c=0000fffc,838c=0000ffff,8004=00000022,8044=0000001e"
ONES=$(python3 -c "print(','.join('%04x=%08x' % (b + 4 * g, 0xffbf if b + 4 * g == 0x8004 else 0xffff) for b in range(0x8000, 0x8400, 0x40) for g in range(5)))")
# what a stock preview that was running when the loader took over might leave in the capture block (invented, to show the masks)
LEFTOVER="b000=00000287,b004=00530010,b008=00000000,b00c=0000000a,b014=800af85a,b018=00240000,b060=02012340,b064=02024f40,4800=00804000"

run() {   # name, seconds, image options and emulator options, then environment assignments
    local name=$1 seconds=$2 options=$3; shift 3
    env "$@" VPCEMU_WTRACE=/dev/stdout $EMU doom $options --headless --seconds "$seconds" --shot "$(python3 -c "print($seconds - 0.2)")":emu-out/"$name".png --scale 2 -v \
        2> emu-out/"$name".log | python3 check_writes.py aggregate emu-out/"$name".json
    grep -E "^vpcemu(-rs)?:" emu-out/"$name".log | cut -c1-200
}
# 1. no sensor (the plain emulator): the image must say so and stay alive
run preview-absent-zero      5 "$PREVIEW --key 3:M:0.3" A=1
run preview-absent-stocklike 5 "$PREVIEW" VPCEMU_SPR="$STOCKLIKE"
run preview-absent-ones      5 "$PREVIEW" VPCEMU_SPR="$ONES"
# 2. invented sensors and capture block: picture from sensor 0, SHUTTER -> sensor 1, M -> sensor 0, BACK keeps a frame, UP and DOWN log
run preview-present 14 "$PREVIEW --shot 3:emu-out/preview-sensor0.png --key 4:SHUTTER:0.3 --shot 7:emu-out/preview-sensor1.png --key 8:M:0.3 --key 11:BACK:0.2 --key 12:DOWN:0.2 --key 12.5:UP:0.2 --key 13:PRINT:0.2" \
    VPCEMU_SPR="$REAL" VPCEMU_SENSOR=1 VPCEMU_DVP=1 VPCEMU_SENSOR_LOG=emu-out/preview-present.sensors.txt VPCEMU_DUMP=2000000:4194304:emu-out/ram.bin
python3 check_sensor_log.py emu-out/preview-present.sensors.txt > emu-out/sensor-table-report.txt || echo "check_sensor_log.py: PROBLEMS"
tail -1 emu-out/sensor-table-report.txt
python3 fetch_frame.py emu-out/preview-fetched.png --memory emu-out/ram.bin --raw emu-out/preview-fetched.nv21 | tee emu-out/fetch-report.txt
rm -f emu-out/ram.bin
run preview-present-zero     5 "$PREVIEW" A=1 VPCEMU_SENSOR=1 VPCEMU_DVP=1
run preview-present-ones     5 "$PREVIEW" VPCEMU_SPR="$ONES" VPCEMU_SENSOR=1 VPCEMU_DVP=1
run preview-present-leftover 5 "$PREVIEW" VPCEMU_SPR="$REAL,$LEFTOVER" VPCEMU_SENSOR=1 VPCEMU_DVP=1
# slow frames (a dim room: 80 ms), and a display slower than the sensor cannot happen at these rates
run preview-slow 6 "$PREVIEW" VPCEMU_SPR="$REAL" VPCEMU_SENSOR=1 VPCEMU_DVP=1 VPCEMU_DVP_MS=80.4
# no tearing-effect event at all (the emulator's TE model is invented, see ../../emu-rs/core/src/lab.rs): three frames wait 40 ms each, then unsynchronised
run preview-note 6 "$PREVIEW" VPCEMU_SPR="$REAL" VPCEMU_SENSOR=1 VPCEMU_DVP=1 VPCEMU_TE_MS=0
# 3. the sensor answers but sends no frames; and it stops after 20 frames: restarts, then the message
run preview-noframes 9 "$PREVIEW" VPCEMU_SPR="$REAL" VPCEMU_SENSOR=1
run preview-stall   12 "$PREVIEW" VPCEMU_SPR="$REAL" VPCEMU_SENSOR=1 VPCEMU_DVP=1 VPCEMU_DVP_STALL=20
# 4. PB6 high at start: nothing on the sensor or capture side
run preview-pb6high 3 "$PREVIEW" VPCEMU_SPR="$STOCKLIKE,8004=00000040" VPCEMU_SENSOR=1 VPCEMU_DVP=1
# 5. power-off with the picture running: POWER held from 4.5 s, released at 9 s
env VPCEMU_SPR="$REAL" VPCEMU_SENSOR=1 VPCEMU_DVP=1 VPCEMU_WTRACE=/dev/stdout $EMU doom $PREVIEW --headless --seconds 12 --key 4.5:POWER:4.5 -v \
    2> emu-out/preview-poweroff.log | python3 check_writes.py aggregate emu-out/preview-poweroff.json
grep -E "^vpcemu(-rs)?:" emu-out/preview-poweroff.log | cut -c1-200
# 6. the DOOM image, for the comparison of everything that is not this folder's code
run doom-zero      8 "$DOOM" A=1
run doom-stocklike 8 "$DOOM" VPCEMU_SPR="$STOCKLIKE"
run doom-ones      8 "$DOOM" VPCEMU_SPR="$ONES"
env VPCEMU_SPR="$STOCKLIKE" VPCEMU_WTRACE=/dev/stdout $EMU doom $DOOM --headless --seconds 14 --key 5:POWER:5 -v \
    2> emu-out/doom-poweroff.log | python3 check_writes.py aggregate emu-out/doom-poweroff.json
grep -E "^vpcemu(-rs)?:" emu-out/doom-poweroff.log | cut -c1-200

python3 check_writes.py list emu-out/preview-*.json > emu-out/writes-by-pc.txt
python3 check_disasm.py -v > emu-out/disasm-report.txt || echo "check_disasm.py: PROBLEMS, see emu-out/disasm-report.txt"
python3 check_writes.py report --image emu-out/preview-*.json --doom emu-out/doom-*.json > emu-out/writes-report.txt || echo "check_writes.py: PROBLEMS"
tail -5 emu-out/writes-report.txt; tail -2 emu-out/disasm-report.txt
