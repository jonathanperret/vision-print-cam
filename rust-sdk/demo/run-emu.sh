#!/bin/bash
# Runs build/vpc-demo.manifest.json in emu-rs three times, with scripted keys. Host only: no USB, no camera.
#   tour      every screen in turn; screenshots and the sound as WAV
#   panic     INFO, PRINT held 2.5 s: the deliberate panic and its screen
#   poweroff  POWER held 3.5 s from the menu: the emulator must stop with "power off"
# Output in build/emu/.
set -euo pipefail
cd "$(dirname "$0")"
EMU=../../emu-rs/target/release/vpcemu-rs
M=build/vpc-demo.manifest.json
OUT=build/emu
mkdir -p $OUT
keys() { for k in "$@"; do printf -- '--key %s ' "$k"; done; }
shots() { for s in "$@"; do printf -- '--shot %s:%s/%s.png ' "${s%%:*}" "$OUT" "${s#*:}"; done; }

# tour: menu, FIRE (wind, colours), SPACE (two solids), ROCKS (steer and fire), KEYS (every key), INFO
$EMU doom --manifest $M --no-wad --seconds 40 --scale 2 --wav $OUT/tour.wav \
    $(keys 2.5:SHUTTER:0.15 4.6:UP:0.15 5.6:M:0.15 7:BACK:0.15 \
           8:DOWN:0.15 8.6:SHUTTER:0.15 10.6:SHUTTER:0.15 12.4:BACK:0.15 \
           13.4:DOWN:0.15 14:SHUTTER:0.15 16:SHUTTER:1.2 17.4:UP:0.4 18:SHUTTER:1.5 19.7:DOWN:0.6 20.5:SHUTTER:1.8 22.5:UP:0.3 23:SHUTTER:1.5 25:BACK:0.15 \
           26:DOWN:0.15 26.6:SHUTTER:0.15 28:UP:0.2 28.5:DOWN:0.2 29:M:0.2 29.5:SHUTTER:0.2 30:PRINT:0.2 30.5:POWER:0.2 31:BACK:1.3 \
           33:DOWN:0.15 33.6:SHUTTER:0.15) \
    $(shots 1.6:menu 4.4:fire 6.8:fire-gas 10.4:space-ico 12.2:space-cube 15.2:rocks-ready 21.3:rocks-play 24.6:rocks-play2 30.9:keys 34.6:menu-info 39.5:info) \
    > $OUT/tour.log 2>&1

# panic: INFO, then PRINT held
$EMU doom --manifest $M --no-wad --seconds 9 --scale 2 \
    $(keys 1.5:UP:0.15 2.1:SHUTTER:0.15 3.5:PRINT:2.5) $(shots 8.5:panic) > $OUT/panic.log 2>&1

# poweroff: POWER held from the menu
$EMU doom --manifest $M --no-wad --seconds 8 --scale 2 \
    $(keys 2:POWER:3.5) $(shots 3.5:power-hold 5.3:goodbye) > $OUT/poweroff.log 2>&1 || true

grep -h "uart\|power\|stop" $OUT/tour.log $OUT/panic.log $OUT/poweroff.log | grep -v "^\[shot" | cut -c1-170
