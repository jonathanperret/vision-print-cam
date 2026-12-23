#!/bin/bash
# Run the drive image in the Rust emulator with photo-print's bench models and checks (tools/p5check.py). Host only: no USB, no camera.
#   (cd ../../emu && cargo build --release -p vpcemu) && make && ./run_emu_checks.sh
# Needs the DOOM image's write lists, as ../pd1000/run_emu_checks.sh (DOOM_LISTS: the folder with c-programs/photo-print/ and c-programs/preview/).
# Output in emu-out/: per run a log, the write list, the head log and its check, the paper, a screenshot; then the reports.
set -eu
cd "$(dirname "$0")"
mkdir -p emu-out; rm -f emu-out/check-*
ROOT=../..
EMU=$ROOT/emu/target/release/vpcemu
CHECK="python3 tools/p5check.py"
PAGE=$($ROOT/appotech-sdk/toolchain/install/bin/or1k-appotech-elf-nm build/drive.elf | awk '$3 ~ /printer4PAGE$/ { print $1 }')
LISTS=${DOOM_LISTS:-$ROOT}
export VPCEMU_TIMER3=1
STOCKLIKE="8000=00000280,8004=00000022,8044=0000001e,800c=0000f8f6,804c=0000dbfc,808c=0000a000,810c=0000fffc,838c=0000ffff,8868=0456da2e,8848=01014003,884c=80000001,8850=37010001,8348=00000b43,9090=0000008f,9094=00000080"
GOOD="VPCEMU_SPR=$STOCKLIKE VPCEMU_ADC1=812 VPCEMU_PAPER=present"
MENU="--key 3:M:0.15 --key 3.6:UP:0.15"      # to the postcard line; PRINT held there prints

run() {   # name, expect (c-programs/photo-print/check_writes.py), lines the head must get (0: no head check), seconds, options, "--", environment
    local name=check-$1 expect=$2 lines=$3 seconds=$4; shift 4
    local options=()
    while [ "$1" != "--" ]; do options+=("$1"); shift; done; shift
    env "$@" VPCEMU_WTRACE=/dev/stdout VPCEMU_HEAD=emu-out/"$name".head $EMU build/DRIVE.APX "${options[@]}" \
        --dump "${PAGE}:2ee00:emu-out/$name-page.raw" --paper emu-out/"$name"-paper.png --seconds "$seconds" \
        --shot "$(python3 -c "print($seconds - 0.2)")":emu-out/"$name".png -v 2> emu-out/"$name".log | $CHECK aggregate emu-out/"$name".json "$expect" 2> /dev/null
    {
        echo "== $name"
        sed -n 's/.*\(DRIVE: \(no \|post\|power\).*\)/   \1/p; s/.*\(apx: .*\)/   \1/p; s/.*\(RUST PANIC.*\)/   \1/p' emu-out/"$name".log | cut -c1-230
        if [ "$lines" != 0 ]; then
            python3 $ROOT/c-programs/photo-print/check_head.py emu-out/"$name".head --buffer emu-out/"$name"-page.raw --lines 500 --expect-lines "$lines" \
                --png emu-out/"$name"-printed.png > emu-out/"$name".head.txt || true
            grep -E "^problems" emu-out/"$name".head.txt | cut -c1-200
        fi
    } > emu-out/"$name".txt
}
# the card: 500 lines and the stock 80-line feed, four half-steps each
run card      steps:2320 500 18 $MENU --key 4.3:PRINT:1.5 -- $GOOD &
# let go too soon: nothing
run short     refuse     0   7  $MENU --key 4.3:PRINT:0.6 -- $GOOD &
# a drive with every key, no postcard
run drive     refuse     0   30 $MENU --key 4.3:DOWN:0.15 --key 4.8:SHUTTER:0.15 --key 6:UP:0.2 --key 7:UP:0.2 --key 10:SHUTTER:0.5 --key 12:M:0.2 --key 14:BACK:0.3 \
    --key 18:PRINT:0.8 --key 20:DOWN:3 --key 24:DOWN:1 --key 27:POWER:0.3 -- $GOOD &
wait
# (paperout: the paper ends at 7.666 s, between half-steps 394 and 395; the half-steps by then, about a hundred lines, move by a few with every build)
run nopaper   steps:0    0   8  $MENU --key 4.3:PRINT:1.5 -- $GOOD VPCEMU_PAPER=none &
run paperout  steps:394  0   10 $MENU --key 4.3:PRINT:1.5 -- $GOOD VPCEMU_PAPER=out:7.666 &
run hot       steps:0    0   8  $MENU --key 4.3:PRINT:1.5 -- $GOOD VPCEMU_ADC1=400 &
run pb6high   abort      0   7  $MENU --key 4.3:PRINT:1.5 -- $GOOD VPCEMU_SPR="$STOCKLIKE,8004=00000062" &
wait
run motorhigh refuse     0   7  $MENU --key 4.3:PRINT:1.5 -- $GOOD VPCEMU_SPR="$STOCKLIKE,800c=0000f8f7" &
run poweroff  refuse     0   9  $MENU --key 4.3:POWER:3.8 -- $GOOD &
wait
cat emu-out/check-*[a-z0-9].txt | grep -v "^register"
$CHECK phases emu-out/check-*.json > emu-out/phase-trace.txt || echo "phases: PROBLEMS, see emu-out/phase-trace.txt"
$CHECK disasm -v > emu-out/disasm-report.txt || echo "check_disasm: PROBLEMS, see emu-out/disasm-report.txt"
$CHECK report --image emu-out/check-*.json --doom "$LISTS"/c-programs/photo-print/emu-out/doom-*.json "$LISTS"/c-programs/preview/emu-out/doom-*.json > emu-out/writes-report.txt \
    || echo "check_writes: PROBLEMS, see emu-out/writes-report.txt"
echo "disassembly:"; grep "problems:" emu-out/disasm-report.txt
echo "register writes:"; grep "problems:" -A20 emu-out/writes-report.txt | grep -v "^register\|^[0-9a-f]\{4\} \|^$" | grep -v "^--"
