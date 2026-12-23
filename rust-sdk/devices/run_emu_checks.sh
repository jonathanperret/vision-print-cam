#!/bin/bash
# Run the devices image in the Rust emulator with the emulator's bench models and the printing checks (see tools/p5check.py). Host only: no USB, no camera.
#   (cd ../../emu && cargo build --release -p vpcemu) && make && ./run_emu_checks.sh
# The sensors, the capture block, the paper and the card are the
# emulator's invented models: these runs check the program and its register writes, not the hardware.
# Output in emu-out/: per run a log, the write list, the head log and its check, the paper, screenshots; then the reports.
set -eu
cd "$(dirname "$0")"
rm -rf emu-out; mkdir -p emu-out
ROOT=../..
EMU=$ROOT/emu/target/release/vpcemu
CHECK="python3 tools/p5check.py"
PAGE=$($ROOT/appotech-sdk/toolchain/install/bin/or1k-appotech-elf-nm build/devices.elf | awk '$3 ~ /printer4PAGE$/ { print $1 }')
export VPCEMU_TIMER3=1 VPCEMU_TE_MS=16.7 VPCEMU_SENSOR=1 VPCEMU_DVP=1
python3 ../pd1000/tools/gen_scene.py busy emu-out/busy.pgm
python3 -c "import sys; sys.stdout.buffer.write(bytes((i*7+i//251)&255 for i in range(5000)))" > emu-out/hello.txt
python3 $ROOT/emu/tools/mkfat32.py emu-out/card.img HELLO.TXT=emu-out/hello.txt APPS/GAME.APX=@x > /dev/null
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-numbered.img PHOTOS/IMG0041.BMP=@x PHOTOS/NOTES.TXT=@y > /dev/null
head -c 67108864 /dev/zero > emu-out/card-blank.img

STOCKLIKE="8000=00000280,8004=00000022,8044=0000001e,800c=0000f8f6,804c=0000dbfc,808c=0000a000,810c=0000fffc,838c=0000ffff,8868=0456da2e,8848=01014003,884c=80000001,8850=37010001,8348=00000b43,9090=0000008f,9094=00000080"
GOOD="VPCEMU_SPR=$STOCKLIKE VPCEMU_ADC1=812 VPCEMU_PAPER=present"

run() {   # name, expect (../apx/tools/check_writes.py), lines the head must get (0: no head check), page lines, seconds, options, "--", environment
    local name=$1 expect=$2 lines=$3 page=$4 seconds=$5; shift 5
    local options=()
    while [ "$1" != "--" ]; do options+=("$1"); shift; done; shift
    echo "== $name"
    env "$@" VPCEMU_WTRACE=/dev/stdout VPCEMU_HEAD=emu-out/"$name".head $EMU build/DEVICES.APX --scene emu-out/busy.pgm \
        "${options[@]}" --dump "${PAGE}:$(printf %x $((384 * page))):emu-out/$name-page.raw" --paper emu-out/"$name"-paper.png \
        --seconds "$seconds" -v 2> emu-out/"$name".log | $CHECK aggregate emu-out/"$name".json "$expect" 2> /dev/null
    sed -n 's/.*\(devices: .*\)/   \1/p; s/.*\(apx: .*\)/   \1/p; s/.*\(RUST PANIC.*\)/   \1/p' emu-out/"$name".log | awk '!seen[$0]++' | cut -c1-230
    if [ "$lines" != 0 ]; then
        python3 $ROOT/rust-sdk/apx/tools/check_head.py emu-out/"$name".head --buffer emu-out/"$name"-page.raw --lines "$page" --expect-lines "$lines" \
            --png emu-out/"$name"-printed.png > emu-out/"$name".head.txt || true
        grep -E "^problems" emu-out/"$name".head.txt | cut -c1-200
    fi
}
. $ROOT/tools/parallel-runs.sh
# the text page (220 lines + feed 80), then a second one soon after: it prints at once, no wait between jobs
run page     steps:1200,1200 220 220 34 --sd emu-out/card.img --shot 3.8:emu-out/live.png --key 4:UP:0.2 --shot 5:emu-out/printing.png --key 11.5:UP:0.2 -- $GOOD
# photo: as from the flash, where the stock boot has not set the printer's pins up. They start as inputs with a function, a pull-up and a
# force-low (invented: the state at power-on is unknown), so that each bit printhead.rs's cold_setup writes is seen
COLD=$(python3 -c "
start = {0x8050: 0x3e9, 0x8110: 0x3ff}      # the emulator's own values on bank E, the screen's pins (emu/core/src/soc.rs)
print(','.join('%04x=%08x' % (base + 4 * bank, bits | start.get(base + 4 * bank, 0)) for base in (0x8040, 0x8080, 0x80c0, 0x8100, 0x8140, 0x8200)
               for bank, bits in ((0, 0x208), (1, 0x60), (3, 1), (4, 0xc00))))")
run photo    steps:2368      512 512 22 --key 4:PRINT:0.2 -- $GOOD VPCEMU_SPR=$COLD
run selfie   steps:2368      512 512 25 --key 4:M:0.2 --key 8:PRINT:0.2 -- $GOOD
run feed     steps:320       0   1   9  --key 4:DOWN:0.2 -- $GOOD
# the card: listing, a photo saved twice, the listing again
run card     refuse          0   1   24 --sd emu-out/card.img --sd-out emu-out/card-after.img --key 4:BACK:0.2 --shot 6:emu-out/info.png --key 7:BACK:0.2 \
    --key 9:SHUTTER:0.2 --key 15:SHUTTER:0.2 --key 21:BACK:0.2 --shot 23.5:emu-out/info2.png -- $GOOD
run numbered refuse          0   1   12 --sd emu-out/card-numbered.img --sd-out emu-out/card-numbered-after.img --key 4:SHUTTER:0.2 -- $GOOD
run nocard   refuse          0   1   12 --key 4:SHUTTER:0.2 --shot 6:emu-out/nocard.png --key 8:BACK:0.2 --shot 10.5:emu-out/nocard-info.png -- $GOOD
run blank    refuse          0   1   9  --sd emu-out/card-blank.img --sd-out emu-out/card-blank-after.img --key 4:SHUTTER:0.2 -- $GOOD
# saving and printing in one session: the head's supply must come on with the card at rest
run both     steps:2368      512 512 30 --sd emu-out/card.img --key 4:SHUTTER:0.2 --key 7:PRINT:0.2 --key 20:BACK:0.2 -- $GOOD
# The printer driver's refusals and stops: tested here for every program that prints, so the other suites only test their own reactions
# (80 lines printed when the paper or the head stops the job: 320 half-steps; the paper ends between
# half-steps 320 and 321, the head gets hot during the 80th line)
run nopaper  steps:0         0   1   9  --key 4:PRINT:0.2 --shot 6.5:emu-out/nopaper.png -- $GOOD VPCEMU_PAPER=none
run paperout steps:380       0   1   14 --key 4:PRINT:0.2 -- $GOOD VPCEMU_PAPER=out:6.747
run hot      steps:0         0   1   9  --key 4:PRINT:0.2 -- $GOOD VPCEMU_ADC1=400
# the thermistor unplugged, or shorted
run thermopen  steps:0       0   1   9  --key 4:PRINT:0.2 -- $GOOD VPCEMU_ADC1=1010
run thermshort steps:0       0   1   9  --key 4:PRINT:0.2 -- $GOOD VPCEMU_ADC1=30
run hotmid   steps:380       0   1   14 --key 4:PRINT:0.2 -- $GOOD VPCEMU_ADC1_AT=6.736:400
run pb6high  abort           0   1   7  --key 4:PRINT:0.2 --shot 6.5:emu-out/pb6high.png -- $GOOD VPCEMU_SPR="$STOCKLIKE,8004=00000062"
run motorhigh refuse         0   1   10 --key 4:PRINT:0.2 -- $GOOD VPCEMU_SPR="$STOCKLIKE,800c=0000f8f7"
run poweroff refuse          0   1   10 --key 4:POWER:3.8 -- $GOOD
runs_done
# the photo's page against a model of the conversion written from the stock code apart from photo.rs
python3 ../apx/tools/photo_tools.py model emu-out/busy.pgm emu-out/photo-model.raw > /dev/null
python3 ../apx/tools/photo_tools.py compare emu-out/photo-page.raw emu-out/photo-model.raw | sed 's/ 0 differ/ same/; s/^.* differ$/PROBLEMS: &/'

python3 tools/check_cards.py
$CHECK phases emu-out/*.json > emu-out/phase-trace.txt || echo "phases: PROBLEMS, see emu-out/phase-trace.txt"
$CHECK disasm -v > emu-out/disasm-report.txt || echo "check_disasm: PROBLEMS, see emu-out/disasm-report.txt"
$CHECK report --image emu-out/*.json > emu-out/writes-report.txt || echo "check_writes: PROBLEMS, see emu-out/writes-report.txt"
echo "disassembly:"; grep "problems:" emu-out/disasm-report.txt
echo "register writes:"; grep "problems:" -A20 emu-out/writes-report.txt | grep -v "^register\|^[0-9a-f]\{4\} \|^$" | grep -v "^--"
