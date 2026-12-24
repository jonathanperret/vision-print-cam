#!/bin/bash
# run_codelaunch_check.sh OUTDIR   builds the code-launch AVI of mkcodelaunch.py and plays it with the stock
# firmware in emu (Play Back page, SHUTTER to play), then checks that our own code actually
# ran.  Also covers --on-play (fires when the clip is played, not when the page opens).
# Needs emu/target/release/vpcemu (or B=path) and python3 (no Pillow).  Emulator only.
OUT=${1:?usage: run_codelaunch_check.sh OUTDIR}
mkdir -p "$OUT" && OUT=$(cd "$OUT" && pwd) || exit 1
cd "$(dirname "$0")/../.." || exit 1
B=${B:-emu/target/release/vpcemu}
[ -x "$B" ] || { echo "no $B: cargo build --release in emu"; exit 1; }

play() {  # NAME EXTRAFLAGS...: build NAME.avi, boot to Play Back, play, dump marker + shot
  python3 re/video/mkcodelaunch.py "$OUT/$1.avi" ${2:-} > /dev/null || exit 1
  python3 emu/tools/mkfat32.py "$OUT/$1.img" VIDEO/MOV00001.AVI="$OUT/$1.avi" > /dev/null
  timeout 100 "$B" --root . --seconds 6.3 --sd "$OUT/$1.img" \
    --key 2.6:DOWN:0.4 --key 3.8:DOWN:0.4 --key 5.6:SHUTTER:0.4 \
    --dump 23a0000:8:"$OUT/$1.mark" --shot 6.2:"$OUT/$1.png" 2>&1 | head -c 2000000 > "$OUT/$1.log"
}
playon() {  # NAME EXTRAFLAGS: --on-play build; run twice -- open+play (fires), and open only (quiet)
  python3 re/video/mkcodelaunch.py "$OUT/$1.avi" ${2:-} --on-play > /dev/null || exit 1
  python3 emu/tools/mkfat32.py "$OUT/$1.img" VIDEO/MOV00001.AVI="$OUT/$1.avi" > /dev/null
  timeout 100 "$B" --root . --seconds 11 --sd "$OUT/$1.img" \
    --key 2.6:DOWN:0.4 --key 3.8:DOWN:0.4 --key 5.6:SHUTTER:0.4 --key 7.5:SHUTTER:0.4 \
    --dump 23a0000:8:"$OUT/$1.mark" 2>&1 | head -c 2000000 > "$OUT/$1.log"
  timeout 100 "$B" --root . --seconds 7.0 --sd "$OUT/$1.img" \
    --key 2.6:DOWN:0.4 --key 3.8:DOWN:0.4 --key 5.6:SHUTTER:0.4 \
    --dump 23a0000:8:"$OUT/$1.open.mark" 2>&1 | head -c 2000000 > "$OUT/$1.open.log"
}
play draw ""
play marker "--marker"
playon markerplay "--marker"

fail=0
check() { if eval "$2"; then echo "ok    $1"; else echo "FAIL  $1"; fail=1; fi; }
exc()  { grep -c -iE exception "$OUT/$1.log"; }
mark() { od -An -tx1 "$OUT/$1.mark" 2>/dev/null | tr -d ' \n'; }
openmark() { od -An -tx1 "$OUT/$1.open.mark" 2>/dev/null | tr -d ' \n'; }
# a row of pixels across the 320x240 shot: the six bands show as vertical columns, dark -> light
bands() { python3 - "$OUT/$1.png" <<'P'
import sys, zlib, struct
d = open(sys.argv[1], 'rb').read(); i = 8; W = H = 0; idat = b''
while i < len(d):
    ln = struct.unpack('>I', d[i:i+4])[0]; t = d[i+4:i+8]; b = d[i+8:i+8+ln]
    if t == b'IHDR': W, H = struct.unpack('>II', b[:8])
    if t == b'IDAT': idat += b
    i += 12 + ln
raw = zlib.decompress(idat); st = W*3+1; row = H//2
vals = [raw[row*st+1+(W*(2*k+1)//12)*3] for k in range(6)]   # centre of each of the six columns
print(' '.join(f'{v:02x}' for v in vals))
P
}

check "draw: our code ran with no exceptions"        '[ "$(exc draw)"   = 0 ]'
check "draw: marker 0xdeadbeef written"              '[ "$(mark draw)"  = efbeadde00000000 ]'
check "draw: six grey bands painted dark->light"     'b=($(bands draw)); [ ${#b[@]} = 6 ] && (( 0x${b[0]} < 0x${b[5]} && 0x${b[0]} < 0x40 && 0x${b[5]} > 0xc0 ))'
check "marker: our code ran with no exceptions"      '[ "$(exc marker)" = 0 ]'
check "marker: marker 0xdeadbeef written"            '[ "$(mark marker)" = efbeadde00000000 ]'
check "on-play: fires on play, no exceptions"        '[ "$(exc markerplay)" = 0 ]'
check "on-play: marker 0xdeadbeef written on play"   '[ "$(mark markerplay)" = efbeadde00000000 ]'
check "on-play: does NOT fire at page open"          '[ "$(openmark markerplay)" != efbeadde00000000 ]'
exit $fail
