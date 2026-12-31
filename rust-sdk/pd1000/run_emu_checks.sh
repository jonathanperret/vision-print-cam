#!/bin/bash
# Two games in the emulator, on a synthetic scene. Host only: no USB, no camera.
#   game     a card that has one species already, under a name in capitals: a shot, its analysis,
#            the start of its receipt, which the head's heat stops; PRINT finishes it from there,
#            until the paper runs out; BACK closes the second alert.
#   begin    a card without a collection: a shot begins one.
# No more, as this is a sample program: the library is tested in ../devices, the collection's file
# in core/tests.
#   (cd ../../emu && cargo build --release -p vpcemu) && ./run_emu_checks.sh
# Output in emu-out/: the logs, screenshots, the paper as the emulator draws it.
set -eu
cd "$(dirname "$0")"
OUT=emu-out
mkdir -p $OUT
python3 tools/gen_scene.py busy $OUT/busy.pgm
python3 tools/gen_collection.py $OUT/one.sav 5
CARD="python3 ../../emu/tools/mkfat32.py --size-mib 40"
$CARD $OUT/one.img APPS/PD1000.SAV=$OUT/one.sav > /dev/null
$CARD $OUT/none.img > /dev/null
run() {
    local name=$1; shift
    ../../emu/target/release/vpcemu build/pd1000.elf --te-ms 16.7 --sensors --dvp \
        --scene $OUT/busy.pgm --adc1 812 --key 5:SHUTTER:0.2 -v "$@" > $OUT/$name.log 2>&1 || true
}
run begin --sd $OUT/none.img --seconds 9.3 &
run game --sd $OUT/one.img --shot 1:$OUT/title.png --shot 4:$OUT/viewfinder.png \
    --shot 7.5:$OUT/developing.png --shot 10.5:$OUT/analysis.png --key 11:PRINT:0.2 \
    --adc1-at 12.5:150 --adc1-at 13:812 --shot 18:$OUT/alert.png --key 18.2:PRINT:0.2 \
    --paper-sensor out:19 --key 20:BACK:0.2 --paper $OUT/paper.png --seconds 21
wait
grep "PD1000: \(shot\|collection\|print\|alert\|further\|back\)" $OUT/game.log
grep "PD1000: collection" $OUT/begin.log
has() {
    grep -q "$2" $OUT/$1.log && return
    echo "PROBLEM: $1: not in its log: $2"
    tail -5 $OUT/$1.log
}
has begin "collection: New(1)"
has game "collection: New(2)"
has game "alert Some(Driver(TooHot)), FinishRows"
has game "print 2: NoPaper; printed [1-9]"
has game "alert Some(Driver(NoPaper)), Close"
has game "back to the hunt"
has game "paper: [1-9][0-9][0-9]* dot rows"
