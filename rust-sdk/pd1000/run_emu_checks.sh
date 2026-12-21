#!/bin/bash
# Run the pd1000 image in the Rust emulator with printer5's bench models and printer5's checks (../../printer5: check_writes.py,
# check_disasm.py, check_head.py, through tools/p5check.py, which only points them at this image). Host only: no USB, no camera.
#   (cd ../../emu-rs && cargo build --release -p vpcemu-rs) && make && ./run_emu_checks.sh
# Needs the DOOM image's write lists, made by ../../printer1/run_emu_checks.sh and ../../preview/run_emu_checks.sh (the reference for every
# register write of the SDK side, as in printer5).
# The capture block sends a synthetic scene (tools/gen_scene.py; the emulator's --scene): "busy" has edges around the reticle, "blank" none.
# Output in emu-out/: per run a log, the write list (.json), the head log (.head) and its check (.head.txt), the receipt buffer dumped
# from memory (-buffer.raw), the paper as the emulator draws it (-paper.png; its darkness curve is invented), the head's reconstruction
# (-printed-strip.png), a screenshot; writes-report.txt, writes-by-pc.txt, phase-trace.txt, disasm-report.txt.
set -eu
cd "$(dirname "$0")"
mkdir -p emu-out
rm -f emu-out/pd1000-*
ROOT=../..
EMU=$ROOT/emu-rs/target/release/vpcemu-rs
CHECK="python3 tools/p5check.py"
HEAD="python3 $ROOT/printer5/check_head.py"
NM=$ROOT/appotech-sdk/toolchain/install/bin/or1k-appotech-elf-nm
TICKET=$($NM build/pd1000.elf | awk '$3 ~ /6TICKET$/ { print $1 }')
DOOM_JSON="$(ls $ROOT/printer1/emu-out/doom-*.json) $(ls $ROOT/preview/emu-out/doom-*.json)"
export VPCEMU_TIMER3=1 VPCEMU_TE_MS=16.7
python3 tools/gen_scene.py busy emu-out/busy.pgm
python3 tools/gen_scene.py blank emu-out/blank.pgm

# printer5's start states (run_emu_checks.sh there)
STOCKLIKE="8000=00000280,8004=00000022,8044=0000001e,800c=0000f8f6,804c=0000dbfc,808c=0000a000,810c=0000fffc,838c=0000ffff,8868=0456da2e,8848=01014003,884c=80000001,8850=37010001,8348=00000b43,9090=0000008f,9094=00000080"
CAM="VPCEMU_SENSOR=1 VPCEMU_DVP=1"

# expect (check_writes.py): steps:H1,H2,... one PB6 window per print, H half-steps in each (a receipt: 500 lines x 4 + feed 80 x 4 = 2320;
#   0 = PB6 raised, then the job refused); refuse = PB6 never written; abort = nothing from printer_stock.c but pst_strobe_low.
# lines (check_head.py): complete lines the head must receive in every window that printed (0: no head check).
run() {   # name, expect, lines, seconds, scene, then emulator options, then "--", then environment assignments
    local name=pd1000-$1 expect=$2 lines=$3 seconds=$4 scene=$5; shift 5
    local options=()
    while [ "$1" != "--" ]; do options+=("$1"); shift; done; shift
    env $CAM "$@" VPCEMU_WTRACE=/dev/stdout VPCEMU_HEAD=emu-out/"$name".head $EMU run build/pd1000.manifest.json --scene emu-out/$scene.pgm \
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
# SHUTTER at 5 s (presence: shot, develop, print), at 19 s (closes the result screen, as any key), at 20.5 s (within 5 s of the end of the
# print: "cooling", nothing), at 25 s (second print)
# (its head check compares both prints with the buffer dumped at the end, the second receipt: for window 0 the passes of the receipt
# number differ, NO. 001 against NO. 002, 896 passes on 2026-12-21; window 1 must match exactly)
run stocklike steps:2320,2320 500 42 busy --key 5:SHUTTER:0.2 --key 19:SHUTTER:0.2 --key 20.5:SHUTTER:0.2 --key 25:SHUTTER:0.2 \
    --shot 6:emu-out/pd1000-stocklike-developing.png --shot 12:emu-out/pd1000-stocklike-printing.png --shot 18.5:emu-out/pd1000-stocklike-result.png \
    --shot 20.9:emu-out/pd1000-stocklike-cooling.png -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_PAPER=present
run zero      steps:2320      500 22 busy --key 5:PRINT:0.2 -- VPCEMU_SPR="8004=00000020" VPCEMU_ADC1=812 VPCEMU_PAPER=present
# nothing in front of the camera: SHUTTER and PRINT do nothing
run blank     refuse          0   10 blank --key 5:SHUTTER:0.2 --key 7:PRINT:0.2 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_PAPER=present
# BACK held: the selfie sensor (index 1), then a shot with it
run lens      steps:2320      500 26 busy --key 4:BACK:1.4 --key 9:SHUTTER:0.2 --shot 7:emu-out/pd1000-lens-live.png -- \
    VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_PAPER=present
run nopaper   steps:0         0   12 busy --key 5:SHUTTER:0.2 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_PAPER=none
run paperout  steps:440       0   20 busy --key 5:SHUTTER:0.2 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_PAPER=out:10
run hot       steps:0         0   12 busy --key 5:SHUTTER:0.2 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=400 VPCEMU_PAPER=present
run hotmid    steps:440       0   20 busy --key 5:SHUTTER:0.2 -- VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_ADC1_AT=10:400 VPCEMU_PAPER=present
run pb6high   abort           0   9  busy --key 5:SHUTTER:0.2 -- VPCEMU_SPR="$STOCKLIKE,8004=00000062" VPCEMU_ADC1=812 VPCEMU_PAPER=present
run motorhigh refuse          0   14 busy --key 5:SHUTTER:0.2 -- VPCEMU_SPR="$STOCKLIKE,800c=0000f8f7" VPCEMU_ADC1=812 VPCEMU_PAPER=present
run latchlow  refuse          0   14 busy --key 5:SHUTTER:0.2 -- VPCEMU_SPR="$STOCKLIKE,8004=00000002" VPCEMU_ADC1=812 VPCEMU_PAPER=present
# M tap (French), M held (sound off), POWER held 3.5 s: power off
run poweroff  refuse          0   14 busy --key 4:M:0.2 --key 5:M:1.3 --shot 4.6:emu-out/pd1000-poweroff-french.png --key 8:POWER:3.8 -- \
    VPCEMU_SPR="$STOCKLIKE" VPCEMU_ADC1=812 VPCEMU_PAPER=present

$CHECK list emu-out/pd1000-*.json > emu-out/writes-by-pc.txt
$CHECK phases emu-out/pd1000-*.json > emu-out/phase-trace.txt || echo "phases: PROBLEMS, see emu-out/phase-trace.txt"
$CHECK disasm -v > emu-out/disasm-report.txt || echo "check_disasm: PROBLEMS, see emu-out/disasm-report.txt"
$CHECK report --image emu-out/pd1000-*.json --doom $DOOM_JSON > emu-out/writes-report.txt || echo "check_writes: PROBLEMS, see emu-out/writes-report.txt"
grep '^#' emu-out/phase-trace.txt | grep -v 'intervals' | cut -c1-200
grep -L "^problems: none" emu-out/pd1000-*.head.txt | sed 's/^/HEAD CHECK PROBLEMS: /' || true
tail -n 5 emu-out/writes-report.txt; tail -n 2 emu-out/disasm-report.txt
