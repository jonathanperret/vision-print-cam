#!/bin/bash
# bracket in the emulator. A burst brought on the card (three shots of a made-up scene, or HDR_SHOTS=.../B001) merged by the camera's code gives
# byte for byte what the same code gives on the computer; an HDR photo taken; a burst whole on the card at exposures two stops apart; and
# apx/src/hdr.rs's own tests. The emulator's pictures do not change with the exposure. Output: emu-out/
set -eu
cd "$(dirname "$0")"
rm -rf emu-out; mkdir -p emu-out
python3 ../pd1000/tools/gen_scene.py busy emu-out/busy.pgm
rustc --edition 2024 --test -O ../apx/src/hdr.rs -o emu-out/hdr-test 2> emu-out/hdr-test.txt || { echo "PROBLEM: hdr.rs"; tail -5 emu-out/hdr-test.txt; }
[ -n "${HDR_SHOTS:-}" ] || export HDR_SHOTS=$PWD/emu-out/made HDR_MAKE=1
HDR_OUT=emu-out/merged.yuv emu-out/hdr-test --nocapture >> emu-out/hdr-test.txt 2>&1 || { echo "PROBLEM: hdr.rs"; tail -12 emu-out/hdr-test.txt; }
python3 ../../emu/tools/mkfat32.py emu-out/card.img HDR/B001_1.YUV="${HDR_SHOTS}_1.YUV" HDR/B001_2.YUV="${HDR_SHOTS}_2.YUV" HDR/B001_3.YUV="${HDR_SHOTS}_3.YUV" > /dev/null
../../emu/target/release/vpcemu build/bracket.elf --timer3 --te-ms 16.7 --sensors --dvp --dvp-ms 40 --scene emu-out/busy.pgm --sd emu-out/card.img \
    --sd-out emu-out/after.img --key 4:DOWN:0.2 --key 10:UP:0.2 --key 17:SHUTTER:0.2 --shot 3.5:emu-out/live.png --seconds 22 -v > emu-out/run.log 2>&1 || true
for text in 'saved /HDR/B001$' 'saved /HDR/H001$' 'saved /HDR/B002$' 'fixed 604 lines, sent.*says Some(604)' 'fixed 37 lines, sent.*says Some(37)' \
    'lines: .151, 604, 37.'; do
    grep -q "$text" emu-out/run.log || echo "PROBLEM: no $text"
done
# a new file on this card is in one piece
python3 -c '
card, same = (open("emu-out/" + n, "rb").read() for n in ("after.img", "merged.yuv"))
print("merge: as on the computer" if same in card else "PROBLEM: the merge on the card is not the one of the computer")'
! grep "RUST PANIC" emu-out/run.log | sed 's/^/PROBLEM: /' | grep . || true
echo "bracket: done"
