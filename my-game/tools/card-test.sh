#!/bin/sh
# Tests the score on the card: a game that eats one food and runs into the wall saves 1; a second run reads it back.
# Needs the emulator (emu/target/release/vpcemu), dosfstools (mkfs.fat, fsck.fat) and the build (tools/build.sh).
set -e
cd "$(dirname "$0")/.."
EMU=${EMU:-../emu/target/release/vpcemu}
mkdir -p build
printf '\164\001\000\000' > build/food20.bin          # food at cell (20, 11), where the snake goes
for kind in 16 32; do
  rm -f build/card$kind-*.img
  if [ $kind = 16 ]; then mkfs.fat -F 16 -C build/card$kind-0.img 65536 >/dev/null
  else mkfs.fat -F 32 -C build/card$kind-0.img 131072 >/dev/null; fi
  echo "== FAT$kind card"
  $EMU --ram 02000000:build/code.bin --ram 02008000:build/bytes.bin --entry 02000000 \
       --sd build/card$kind-0.img --sd-out build/card$kind-1.img \
       --key 0.5:SHUTTER:0.2 --ram-at 0.8:02300020:build/food20.bin \
       --seconds 6 --shot 5.5:build/fat$kind-game-over.png > build/card$kind-run1.log 2>&1
  grep 'SD card:' build/card$kind-run1.log | sed 's/^vpcemu: /   run 1: /'
  fsck.fat -n build/card$kind-1.img 2>&1 | tail -1 | sed 's/^/   fsck: /'
  $EMU --ram 02000000:build/code.bin --ram 02008000:build/bytes.bin --entry 02000000 \
       --sd build/card$kind-1.img --sd-out build/card$kind-2.img \
       --seconds 2.5 --shot 2:build/fat$kind-title-again.png > build/card$kind-run2.log 2>&1
  echo "   run 2 reads the card: $(grep -c 'SD card:' build/card$kind-run2.log) log line(s), see build/fat$kind-title-again.png"
done
