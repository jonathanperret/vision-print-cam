#!/bin/bash
# Runs build/demo.elf in emu with scripted keys, in four sessions, or only the panic one (./run-emu.sh panic, what the checks run). Host only: no USB, no camera.
#   tour      every screen in turn; screenshots and the sound as WAV
#   panic     INFO, PRINT held 2.5 s: the deliberate panic and its screen
#   poweroff  POWER held 3.5 s from the menu: the emulator must stop with "power off"
#   keytone   KEYS, each key held 0.6 s in turn: the tone's pitch per key, measured in the WAV (keytone.txt)
# Output in build/emu/.
set -euo pipefail
cd "$(dirname "$0")"
EMU=../../emu/target/release/vpcemu
M=build/demo.elf
OUT=build/emu
mkdir -p $OUT
keys() { for k in "$@"; do printf -- '--key %s ' "$k"; done; }
shots() { for s in "$@"; do printf -- '--shot %s:%s/%s.png ' "${s%%:*}" "$OUT" "${s#*:}"; done; }

if [ "${1:-}" != panic ]; then
# tour: menu, FIRE (wind, colours), SPACE (two solids), ROCKS (steer and fire), KEYS (every key), INFO
$EMU $M --seconds 40 --scale 2 --wav $OUT/tour.wav \
    $(keys 2.5:SHUTTER:0.15 4.6:UP:0.15 5.6:M:0.15 7:BACK:0.15 \
           8:DOWN:0.15 8.6:SHUTTER:0.15 10.6:SHUTTER:0.15 12.4:BACK:0.15 \
           13.4:DOWN:0.15 14:SHUTTER:0.15 16:SHUTTER:1.2 17.4:UP:0.4 18:SHUTTER:1.5 19.7:DOWN:0.6 20.5:SHUTTER:1.8 22.5:UP:0.3 23:SHUTTER:1.5 25:BACK:0.15 \
           26:DOWN:0.15 26.6:SHUTTER:0.15 28:UP:0.2 28.5:DOWN:0.2 29:M:0.2 29.5:SHUTTER:0.2 30:PRINT:0.2 30.5:POWER:0.2 31:BACK:1.3 \
           33:DOWN:0.15 33.6:SHUTTER:0.15) \
    $(shots 1.6:menu 4.4:fire 6.8:fire-gas 10.4:space-ico 12.2:space-cube 15.2:rocks-ready 21.3:rocks-play 24.6:rocks-play2 30.9:keys 34.6:menu-info 39.5:info) \
    > $OUT/tour.log 2>&1
fi

# panic: INFO, then PRINT held
$EMU $M --seconds 9 --scale 2 \
    $(keys 1.5:UP:0.15 2.1:SHUTTER:0.15 3.5:PRINT:2.5) $(shots 8.5:panic) > $OUT/panic.log 2>&1
grep -q "RUST PANIC" $OUT/panic.log || { echo "PROBLEM: no panic in $OUT/panic.log"; exit 1; }
[ "${1:-}" != panic ] || exit 0

# poweroff: POWER held from the menu
$EMU $M --seconds 8 --scale 2 \
    $(keys 2:POWER:3.5) $(shots 3.5:power-hold 5.3:goodbye) > $OUT/poweroff.log 2>&1 || true

# keytone: the emulator gives one ladder value per key (the last key pressed wins), so only single keys can be tried here
$EMU $M --seconds 10.5 --scale 2 --wav $OUT/keytone.wav \
    $(keys 1.5:DOWN:0.15 1.8:DOWN:0.15 2.1:DOWN:0.15 2.6:SHUTTER:0.15 \
           3.5:POWER:0.6 4.5:UP:0.6 5.5:SHUTTER:0.6 6.5:BACK:0.6 7.5:M:0.6 8.5:PRINT:0.6 9.5:DOWN:0.6) \
    $(shots 4.8:keytone-up 8.8:keytone-print) > $OUT/keytone.log 2>&1
python3 - $OUT/keytone.wav > $OUT/keytone.txt <<'PY'
import sys, wave, array
w = wave.open(sys.argv[1]); r = w.getframerate(); a = array.array('h', w.readframes(w.getnframes()))
def window(t0, t1):
    s = a[int(t0 * r):int(t1 * r)]
    rms = (sum(x * x for x in s) / len(s)) ** .5
    crossings = sum(1 for i in range(1, len(s)) if (s[i - 1] < 0) != (s[i] < 0))
    return rms, crossings / 2 / (t1 - t0)
print("key      ladder  level  pitch measured (zero crossings, 0.3 s)")
for name, adc, t in [("POWER", 6, 3.5), ("UP", 131, 4.5), ("SHUTTER", 240, 5.5), ("BACK", 514, 6.5), ("M", 705, 7.5), ("PRINT", 788, 8.5), ("DOWN", 916, 9.5)]:
    rms, hz = window(t + 0.2, t + 0.5)
    print(f"{name:8} {adc:6} {rms:6.0f}  {hz:5.0f} Hz")
# each key is held 0.6 s, the next pressed 0.4 s after; the tone fades over 80 ms and starts 50..130 ms after its key
for t in (4.32, 5.32, 6.32, 7.32, 8.32, 9.32):
    print(f"between keys, {t:.2f}..{t + 0.1:.2f} s: level {window(t, t + 0.1)[0]:.0f}")
PY
cat $OUT/keytone.txt

grep -h "uart\|power\|stop" $OUT/tour.log $OUT/panic.log $OUT/poweroff.log | grep -v "^\[shot" | cut -c1-170
