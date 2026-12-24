#!/bin/bash
# bracket in the emulator: the two bursts of its start and one of SHUTTER are on the card, whole, at exposures two stops apart; and
# fuse.py on a made-up scene if numpy is there. The emulator's pictures do not change with the exposure. Output: emu-out/
set -eu
cd "$(dirname "$0")"
rm -rf emu-out; mkdir -p emu-out
python3 ../pd1000/tools/gen_scene.py busy emu-out/busy.pgm
echo x > emu-out/x.txt; python3 ../../emu/tools/mkfat32.py emu-out/card.img X.TXT=emu-out/x.txt > /dev/null
../../emu/target/release/vpcemu build/bracket.elf --timer3 --te-ms 16.7 --sensors --dvp --dvp-ms 80 --scene emu-out/busy.pgm --sd emu-out/card.img \
    --sd-out emu-out/after.img --key 26:SHUTTER:0.2 --shot 25:emu-out/live.png --seconds 31 -v > emu-out/run.log 2>&1 &
if python3 -c 'import numpy, PIL' 2> /dev/null; then python3 fuse.py --test emu-out/fuse || echo "PROBLEM: fuse.py"; fi
wait
[ "$(grep -c 'saved /HDR/B00[123]$' emu-out/run.log)" = 3 ] || echo "PROBLEM: not three bursts saved"
[ "$(grep -c 'fixed 604 lines, sent.*says Some(604)' emu-out/run.log)" = 3 ] && [ "$(grep -c 'fixed 37 lines, sent.*says Some(37)' emu-out/run.log)" = 3 ] \
    || echo "PROBLEM: exposures"
! grep "RUST PANIC" emu-out/run.log | sed 's/^/PROBLEM: /' | grep . || true
echo "bracket: done"
