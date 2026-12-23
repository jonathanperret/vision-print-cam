#!/bin/bash
# Run the pd1000 image in the Rust emulator with photo-print's bench models and photo-print's checks (../../c-programs/photo-print: check_writes.py,
# check_disasm.py, check_head.py, through tools/p5check.py, which only points them at this image). Host only: no USB, no camera.
#   (cd ../../emu && cargo build --release -p vpcemu) && make && ./run_emu_checks.sh
# Needs the DOOM image's write lists, made by ../../c-programs/photo-print/run_emu_checks.sh and ../../c-programs/preview/run_emu_checks.sh (the reference for every
# register write of the SDK side, as in photo-print).
# The capture block sends a synthetic scene (tools/gen_scene.py; the emulator's --scene): "busy" has edges around the reticle, "blank" none.
# Output in emu-out/: per run a log, the write list (.json), the head log (.head) and its check (.head.txt), the receipt buffer dumped
# from memory (-buffer.raw), the paper as the emulator draws it (-paper.png; its darkness curve is invented), the head's reconstruction
# (-printed-strip.png), a screenshot; writes-report.txt, writes-by-pc.txt, phase-trace.txt, disasm-report.txt.
set -eu
cd "$(dirname "$0")"
mkdir -p emu-out
rm -f emu-out/pd1000-*
ROOT=../..
EMU=$ROOT/emu/target/release/vpcemu
CHECK="python3 tools/p5check.py"
HEAD="python3 $ROOT/c-programs/photo-print/check_head.py"
NM=$ROOT/appotech-sdk/toolchain/install/bin/or1k-appotech-elf-nm
TICKET=$($NM build/pd1000.elf | awk '$3 ~ /6TICKET$/ { print $1 }')
DOOM_JSON="$(ls $ROOT/c-programs/photo-print/emu-out/doom-*.json) $(ls $ROOT/c-programs/preview/emu-out/doom-*.json)"
export VPCEMU_TIMER3=1 VPCEMU_TE_MS=16.7
python3 tools/gen_scene.py busy emu-out/busy.pgm
python3 tools/gen_scene.py blank emu-out/blank.pgm

# photo-print's start states (run_emu_checks.sh there)
STOCKLIKE="8000=00000280,8004=00000022,8044=0000001e,800c=0000f8f6,804c=0000dbfc,808c=0000a000,810c=0000fffc,838c=0000ffff,8868=0456da2e,8848=01014003,884c=80000001,8850=37010001,8348=00000b43,9090=0000008f,9094=00000080"
CAM="VPCEMU_SENSOR=1 VPCEMU_DVP=1"

# expect (check_writes.py): steps:H1,H2,... one PB6 window per print, H half-steps in each (a receipt: 500 lines x 4 + feed 80 x 4 = 2320;
#   0 = PB6 raised, then the job refused); refuse = PB6 never written; abort = nothing from printer_stock.c but pst_strobe_low.
# lines (check_head.py): complete lines the head must receive in every window that printed (0: no head check).
run() {   # name, expect, lines, seconds, scene, then emulator options, then "--", then environment assignments
    local name=pd1000-$1 expect=$2 lines=$3 seconds=$4 scene=$5; shift 5
    local options=()
    while [ "$1" != "--" ]; do options+=("$1"); shift; done; shift
    env $CAM "$@" VPCEMU_WTRACE=/dev/stdout VPCEMU_HEAD=emu-out/"$name".head $EMU build/PD1000.APX --scene emu-out/$scene.pgm \
        "${options[@]+"${options[@]}"}" --dump "${TICKET}:2ee00:emu-out/$name-buffer.raw" \
        --paper emu-out/"$name"-paper.png --seconds "$seconds" --shot "$(python3 -c "print($seconds - 0.2)")":emu-out/"$name".png -v \
        2> emu-out/"$name".log | $CHECK aggregate emu-out/"$name".json "$expect"
    grep -E "^vpcemu(-rs)?: (paper|[0-9.]+ emulated)" emu-out/"$name".log | cut -c1-160
    grep -E "^\[uart.*PD1000: (shot|print|no signal|the last|sensor . start|power|ABORT|printer|[0-9]+ prints)" emu-out/"$name".log | cut -c1-200 | tail -8 || true
    if [ "$lines" != 0 ]; then
        $HEAD emu-out/"$name".head --buffer emu-out/"$name"-buffer.raw --lines 500 --expect-lines "$lines" \
            --png emu-out/"$name"-printed.png > emu-out/"$name".head.txt || true
        grep -E "^  window .* print:|^problems" emu-out/"$name".head.txt | cut -c1-200
    fi
}
# Every time in these runs moved 1.5 s later on 2026-12-21, when a presence started needing a 1 s lock: the sensor's first frame
# comes at about 4.8 s. SHUTTER at 6.5 s (presence: shot, develop, print), at 20.5 s (closes the result screen, as any key), at 22 s
# (second print, just after the first: no wait between prints since build 2026-12-21b). Since 2026-12-21 SHUTTER only develops the
# shot and shows its readings; PRINT, 4 s later, prints it (the prints start about 1 s later than before).
# With the CPU's measured timing the first develop ends at about 11.2 s: PRINT moved from 10.5 to 12 s, and since a print now lasts
# to about 23 s, closing the result screen, the second SHUTTER and its PRINT moved to 24, 25.5 and 31 s.
# (its head check compares both prints with the buffer dumped at the end, the second receipt: for window 0 the passes of the receipt
# number differ, NO. 001 against NO. 002, 896 passes on 2026-12-21; window 1 must match exactly)
run stocklike steps:2320,2320 500 48.5 busy --key 6.5:SHUTTER:0.2 --key 12:PRINT:0.2 --key 24:SHUTTER:0.2 --key 25.5:SHUTTER:0.2 --key 31:PRINT:0.2 \
    --shot 7.5:emu-out/pd1000-stocklike-developing.png --shot 11.4:emu-out/pd1000-stocklike-offer.png --shot 15:emu-out/pd1000-stocklike-printing.png \
    --shot 23.8:emu-out/pd1000-stocklike-result.png \
    -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_PAPER=present
run zero      steps:2320      500 26   busy --key 6.5:SHUTTER:0.2 --key 12:PRINT:0.2 -- VPCEMU_SPR="8004=00000020" VPCEMU_ADC1=812 VPCEMU_PAPER=present
# nothing in front of the camera: SHUTTER and PRINT do nothing
# a shot whose receipt is dropped (BACK at the offer): the printer is never used
run drop      refuse          0   15.5 busy --key 6.5:SHUTTER:0.2 --key 12:BACK:0.2 --shot 11.4:emu-out/pd1000-drop-offer.png -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_PAPER=present
run blank     refuse          0   11.5 blank --key 6.5:SHUTTER:0.2 --key 8.5:PRINT:0.2 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_PAPER=present
# BACK held: the selfie sensor (index 1), then a shot with it
run lens      steps:2320      500 28.5 busy --key 5.5:BACK:1.4 --key 10.5:SHUTTER:0.2 --key 14.5:PRINT:0.2 --shot 8.5:emu-out/pd1000-lens-live.png -- \
    VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_PAPER=present
# (paperout, hotmid: the paper or the head stops the job 111 lines in; the paper ends between half-steps 444 and 445,
# the head gets hot during the 111th line)
run nopaper   steps:0         0   16   busy --key 6.5:SHUTTER:0.2 --key 12:PRINT:0.2 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_PAPER=none
run paperout  steps:444       0   24   busy --key 6.5:SHUTTER:0.2 --key 12:PRINT:0.2 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_PAPER=out:14.325
run hot       steps:0         0   16   busy --key 6.5:SHUTTER:0.2 --key 12:PRINT:0.2 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=400 VPCEMU_PAPER=present
run hotmid    steps:444       0   24   busy --key 6.5:SHUTTER:0.2 --key 12:PRINT:0.2 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_ADC1_AT=14.315:400 VPCEMU_PAPER=present
run pb6high   abort           0   13    busy --key 6.5:SHUTTER:0.2 --key 12:PRINT:0.2 -- VPCEMU_SPR="$STOCKLIKE,8004=00000062" VPCEMU_ADC1=812 VPCEMU_PAPER=present
run motorhigh refuse          0   18   busy --key 6.5:SHUTTER:0.2 --key 12:PRINT:0.2 -- VPCEMU_SPR="$STOCKLIKE,800c=0000f8f7" VPCEMU_ADC1=812 VPCEMU_PAPER=present
run latchlow  refuse          0   18   busy --key 6.5:SHUTTER:0.2 --key 12:PRINT:0.2 -- VPCEMU_SPR="$STOCKLIKE,8004=00000002" VPCEMU_ADC1=812 VPCEMU_PAPER=present
# M tap (French), M held (sound off), POWER held 3.5 s: power off
run poweroff  refuse          0   15.5 busy --key 5.5:M:0.2 --key 6.5:M:1.3 --shot 6.1:emu-out/pd1000-poweroff-french.png --key 9.5:POWER:3.8 -- \
    VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_PAPER=present

$CHECK list emu-out/pd1000-*.json > emu-out/writes-by-pc.txt
$CHECK phases emu-out/pd1000-*.json > emu-out/phase-trace.txt || echo "phases: PROBLEMS, see emu-out/phase-trace.txt"
$CHECK disasm -v > emu-out/disasm-report.txt || echo "check_disasm: PROBLEMS, see emu-out/disasm-report.txt"
$CHECK report --image emu-out/pd1000-*.json --doom $DOOM_JSON > emu-out/writes-report.txt || echo "check_writes: PROBLEMS, see emu-out/writes-report.txt"
grep '^#' emu-out/phase-trace.txt | grep -v 'intervals' | cut -c1-200
grep -L "^problems: none" emu-out/pd1000-*.head.txt | sed 's/^/HEAD CHECK PROBLEMS: /' || true
tail -n 5 emu-out/writes-report.txt; tail -n 2 emu-out/disasm-report.txt
