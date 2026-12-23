#!/bin/bash
# Run the photo-print image in the Rust emulator with its bench models (../../emu, lab.rs: the two INVENTED ID 39 sensors and capture block of
# preview, the TE line, timer 3, the paper sensor, the thermistor, and the INVENTED thermal head with its paper strip) and check what it
# writes and what reaches the head. Host only: no USB, no camera.
#   (cd ../../emu && cargo build --release -p vpcemu) && PATH=$PWD/../../.venv/bin:$PATH make && ./run_emu_checks.sh
# With case names (./run_emu_checks.sh zero paperout), only those runs of the image, with the same checks on them.
# The emulator's capture block delivers its own test pattern (lab.rs dvp_frame_write: a grey ramp, a moving white bar, one white block at
# the left for sensor 0, a black corner at the sensor's bottom left); it takes no picture file. The photo path on a real picture is checked
# on the host instead (photo_tools.py model, see the end of this script).
# Output in emu-out/: per run a log, an aggregated write list, a head log (.head), its check (.head.txt), a screenshot and the emulator's
# paper strip (-paper.png: dot 383 left, first line on top; the darkness curve is invented); for runs that print, the print buffer and the
# photo frame dumped from memory at the end (-buffer.raw, -frame.raw) and the reconstructed print (-printed.png upright, -printed-strip.png
# as the strip comes out, -printed-compare.png); writes-report.txt, writes-by-pc.txt, disasm-report.txt, phase-trace.txt,
# sensor-table-report.txt.
# The DOOM image's write lists (emu-out/doom-*.json) are made here first; preview's (../preview/emu-out/doom-*.json, with the sensors' I2C
# and the TE line) by ../preview/run_emu_checks.sh, to be run before.
set -eu
cd "$(dirname "$0")"
ONLY="$*"
for n in $ONLY; do grep -q "^run $n " run_emu_checks.sh || { echo "PROBLEMS: no case $n"; exit 2; }; done
mkdir -p emu-out
rm -f emu-out/photo-print-*
EMU=../../emu/target/release/vpcemu    # build: (cd ../../emu && cargo build --release -p vpcemu)
export VPCEMU_TIMER3=1 VPCEMU_TE_MS=16.7
NM=../../appotech-sdk/toolchain/install/bin/or1k-appotech-elf-nm
PRINT_BUFFER=$($NM build/photo-print.elf | awk '$3 == "print_buffer" { print $1 }')
PHOTO_FRAME=$($NM build/photo-print.elf | awk '$3 == "photo_frame" { print $1 }')

# Start states (VPCEMU_SPR), printer4's, plus the I2C controller as the stock firmware leaves it (0x9090 = 8f, preview's STOCKLIKE):
#   stocklike   PA9 a HIGH output as the stock init leaves it, PB5 a high output, banks B and D, 8868 and the clocks as the sensorid image
#               read them on the camera, PB6 a low output
#   zero        as from the flash, where the stock boot has not run: registers zero, but the printer's pins inputs with a function, a pull-up
#               and a force-low (invented: the camera's state at power-on is unknown), so that each bit pst_cold_setup writes is seen
#   pb6high     PB6 reading high: the image must stop before writing anything on the printer, sensor or capture side
#   motorhigh   PD0 reading high; motorhighE: PE11 reading high: every job refused, PB6 never written
# Sensors and capture block on in every run (VPCEMU_SENSOR, VPCEMU_DVP). Paper (VPCEMU_PAPER): present / none / out:T. Thermistor
# (VPCEMU_ADC1, VPCEMU_ADC1_AT=T:n): 812 as on the camera.
# expect (check_writes.py): steps:H1,H2,... = one PB6 window per job, H half-steps in each (print 512 lines = 2048 + feed 80 = 320 -> 2368;
#         DOWN = 640; 0 = PB6 raised, then refused); refuse = PB6 never written; abort = nothing written by printer_stock.c (nor sensor/capture).
# lines (check_head.py): complete lines the head must have received in every window that printed (0 = no pulse: no head check).
STOCKLIKE="8000=00000280,8004=00000022,8044=0000001e,800c=0000f8f6,804c=0000dbfc,808c=0000a000,810c=0000fffc,838c=0000ffff,8868=0456da2e,8848=01014003,884c=80000001,8850=37010001,8348=00000b43,9090=0000008f,9094=00000080"
COLD=$(python3 -c "
start = {0x8050: 0x3e9, 0x8110: 0x3ff}      # the emulator's own values on bank E, the screen's pins (emu/core/src/soc.rs)
print(','.join('%04x=%08x' % (base + 4 * bank, bits | start.get(base + 4 * bank, 0)) for base in (0x8040, 0x8080, 0x80c0, 0x8100, 0x8140, 0x8200)
               for bank, bits in ((0, 0x208), (1, 0x60), (3, 1), (4, 0xc00))))")
CAM="VPCEMU_SENSOR=1 VPCEMU_DVP=1"

# The DOOM image from three start states, for the comparison of what is not this folder's code (rust-sdk/*/run_emu_checks.sh use these too)
DOOM_STOCKLIKE="8000=00000280,8004=00000022,8044=0000001e,800c=0000f8f6,804c=0000dbfc,808c=0000a000,810c=0000fffc,838c=0000ffff,8868=0456da2e,8848=01014003,884c=80000001,8850=37010001"
DOOM_ONES=$(python3 -c "print(','.join('%04x=%08x' % (b + 4 * g, 0xffbf if b + 4 * g == 0x8004 else 0xffff) for b in list(range(0x8000, 0x8340, 0x40)) + [0x8380] for g in range(5)))")
doom() {   # name, seconds, then emulator options and environment assignments
    local name=$1 seconds=$2 spr=$3; shift 3
    env -u VPCEMU_TE_MS VPCEMU_SPR="$spr" VPCEMU_WTRACE=/dev/stdout $EMU ../../Action_Digital_Kids_Camera_DOOM/firmware/build/vision-211646/DOOM.APX --seconds "$seconds" "$@" \
        2> emu-out/doom-"$name".log | python3 ../preview/check_writes.py aggregate emu-out/doom-"$name".json
}
doom zero 11 "" & doom stocklike 11 "$DOOM_STOCKLIKE" & doom ones 11 "$DOOM_ONES" & doom poweroff 17 "$DOOM_STOCKLIKE" --key 8:POWER:5 &
wait
[ -z "${DOOM_ONLY:-}" ] || exit 0      # DOOM_ONLY=1: only these write lists
DOOM_JSON="$(ls emu-out/doom-*.json) $(ls ../preview/emu-out/doom-*.json)"

run() {   # name, expect, lines, seconds, then emulator options, then "--", then environment assignments
    [ -z "$ONLY" ] || [[ " $ONLY " = *" $1 "* ]] || return 0
    local name=photo-print-$1 expect=$2 lines=$3 seconds=$4; shift 4
    local options=()
    while [ "$1" != "--" ]; do options+=("$1"); shift; done; shift
    local dumps=()
    [ "$lines" != 0 ] && dumps=(--dump "${PRINT_BUFFER}:30000:emu-out/$name-buffer.raw" --dump "${PHOTO_FRAME}:4b000:emu-out/$name-frame.raw")
    env $CAM "$@" VPCEMU_WTRACE=/dev/stdout VPCEMU_HEAD=emu-out/"$name".head $EMU build/PHOTO.APX "${options[@]}" "${dumps[@]+"${dumps[@]}"}" \
        --paper emu-out/"$name"-paper.png --seconds "$seconds" --shot "$(python3 -c "print($seconds - 0.2)")":emu-out/"$name".png --scale 2 -v \
        2> emu-out/"$name".log | python3 check_writes.py aggregate emu-out/"$name".json "$expect"
    grep -E "^vpcemu(-rs)?:" emu-out/"$name".log | cut -c1-160
    grep -E "^\[uart.*(photo [0-9]|press [0-9]|since launch|refused|REFUSED|stopped|STOPPED|ABORT|no frame)" emu-out/"$name".log | cut -c1-220 | tail -6 || true
    if [ "$lines" != 0 ]; then
        python3 check_head.py emu-out/"$name".head --buffer emu-out/"$name"-buffer.raw --lines 512 --expect-lines "$lines" \
            --png emu-out/"$name"-printed.png > emu-out/"$name".head.txt || true
        grep -E "^  window .* print:|^problems" emu-out/"$name".head.txt | cut -c1-200
        # photo.c against the independent model, on the frame the image really captured
        python3 -c "import sys; d = open(sys.argv[1], 'rb').read(); open(sys.argv[2], 'wb').write(b'P5\n640 480\n255\n' + d)" \
            emu-out/"$name"-frame.raw emu-out/"$name"-frame.pgm
        python3 photo_tools.py model emu-out/"$name"-frame.pgm emu-out/"$name"-model.raw
        python3 photo_tools.py compare emu-out/"$name"-buffer.raw emu-out/"$name"-model.raw | sed "s/^/  photo.c vs model: /"
    fi
}
. ../../tools/parallel-runs.sh
# SHUTTER at 4 s (photo, frozen); PRINT held 1.3 s from 6 s (the job starts 1 s into the hold); BACK at 21 s (live again); DOWN at 27 s (160 lines)
run stocklike  steps:2368,640 512 35 --shot 5:emu-out/photo-print-stocklike-photo.png --shot 10:emu-out/photo-print-stocklike-printing.png \
    --shot 22:emu-out/photo-print-stocklike-live.png --key 4:SHUTTER:0.3 --key 6:PRINT:1.3 --key 21:BACK:0.3 --key 27:DOWN:1.3 -- \
    VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_PAPER=present
run zero       steps:2368     512 20 --key 4:SHUTTER:0.3 --key 6:PRINT:1.3 -- VPCEMU_SPR="$COLD" VPCEMU_ADC1=812 VPCEMU_PAPER=present
# PRINT without a photo (live): nothing; PRINT shorter than 1 s on a photo: nothing; DOWN in live: feed
run noprint    steps:640      0  14 --key 3:PRINT:1.3 --key 5:SHUTTER:0.3 --key 7:PRINT:0.5 --key 8.5:BACK:0.3 --key 9:DOWN:1.3 -- \
    VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_PAPER=present
run nopaper    steps:0,0      0  16 --key 4:SHUTTER:0.3 --key 6:PRINT:1.3 --key 12:DOWN:1.3 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_PAPER=none
# the paper runs out at 9.672 s (between half-steps 430 and 431), during the print: stopped at the next half-line check, no feed
run paperout   steps:430 107 16 --key 4:SHUTTER:0.3 --key 6:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_PAPER=out:9.672
run hot        steps:0        0  10 --key 4:SHUTTER:0.3 --key 6:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=400 VPCEMU_PAPER=present
# 812, then 740 from 9 s (72 counts below the start, band 1): the print goes on, as stock would (no stop on a fall)
run warmmid    steps:2368 512 20 --key 4:SHUTTER:0.3 --key 6:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_ADC1_AT=9:740 VPCEMU_PAPER=present
# 812, then 400 (band 8, the stock refusal band) from 9.672 s: stopped after the line during which it changed
run hotmid     steps:432 108 16 --key 4:SHUTTER:0.3 --key 6:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_ADC1_AT=9.672:400 VPCEMU_PAPER=present
run thermopen  steps:0        0  10 --key 4:SHUTTER:0.3 --key 6:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=1010 VPCEMU_PAPER=present
run thermshort steps:0        0  10 --key 4:SHUTTER:0.3 --key 6:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=30 VPCEMU_PAPER=present
run pb6high    abort          0  8  --key 4:SHUTTER:0.3 --key 6:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE,8004=00000062" VPCEMU_ADC1=812 VPCEMU_PAPER=present
run motorhigh  refuse         0  10 --key 4:SHUTTER:0.3 --key 6:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE,800c=0000f8f7" VPCEMU_ADC1=812 VPCEMU_PAPER=present
run motorhighE refuse         0  6  --key 3:DOWN:1.3 -- VPCEMU_SPR="$STOCKLIKE,8010=00000800" VPCEMU_ADC1=812 VPCEMU_PAPER=present
# the capture block stops after 20 frames (before SHUTTER): SHUTTER must give up (1.5 s per frame) and stay live; no print possible
run noframes   refuse         0  10 --key 4:SHUTTER:0.3 --key 7:PRINT:1.3 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_DVP_STALL=20 VPCEMU_ADC1=812 VPCEMU_PAPER=present
# keys and the power-off path: a photo, the three report pages, POWER held from 9 s while frozen, released at 13.5 s
run poweroff   refuse         0  16 --key 4:SHUTTER:0.3 --key 6:UP:0.3 --key 7:M:0.3 --key 9:POWER:4.5 -- \
    VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_PAPER=present VPCEMU_SENSOR_LOG=emu-out/photo-print-poweroff.sensors.txt
runs_done
if [ -f emu-out/photo-print-poweroff.sensors.txt ]; then      # not there when the poweroff case was left out
    python3 check_sensor_log.py emu-out/photo-print-poweroff.sensors.txt > emu-out/sensor-table-report.txt || echo "check_sensor_log.py: PROBLEMS"
    tail -1 emu-out/sensor-table-report.txt
fi

python3 check_writes.py list emu-out/photo-print-*.json > emu-out/writes-by-pc.txt
python3 check_writes.py phases emu-out/photo-print-*.json > emu-out/phase-trace.txt || echo "check_writes.py phases: PROBLEMS, see emu-out/phase-trace.txt"
python3 check_disasm.py -v > emu-out/disasm-report.txt || echo "check_disasm.py: PROBLEMS, see emu-out/disasm-report.txt"
python3 check_writes.py report --image emu-out/photo-print-*.json --doom $DOOM_JSON > emu-out/writes-report.txt || echo "check_writes.py: PROBLEMS"
grep '^#' emu-out/phase-trace.txt | grep -v 'intervals' | cut -c1-200
grep -L "^problems: none" emu-out/photo-print-*.head.txt | sed 's/^/HEAD CHECK PROBLEMS: /' || true
tail -5 emu-out/writes-report.txt; tail -2 emu-out/disasm-report.txt

# The test card (arrow up, TOP, L, R, a grey wedge) through the model of photo.c (checked equal to photo.c above), drawn as it is printed
python3 photo_tools.py card emu-out/testcard.pgm
python3 photo_tools.py model emu-out/testcard.pgm emu-out/testcard-buffer.raw
python3 photo_tools.py show emu-out/testcard-buffer.raw emu-out/testcard-print.png
python3 photo_tools.py strip emu-out/testcard-buffer.raw emu-out/testcard-strip.png
