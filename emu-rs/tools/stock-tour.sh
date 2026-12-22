#!/bin/bash
# stock-tour.sh OUTDIR  runs the stock firmware in the emulator (vpcemu-rs stock) with the bench's invented camera
# (--sensors --dvp, a made-up colour scene), an invented memory card (--sd) and scripted keys, and writes
# screenshots of the main menu and of each of its six pages to OUTDIR (menu.png, photo.png, video.png, ...) and a
# montage of them (tour.png). Needs dumps/stock-flash.bin and dumps/bootrom.bin (git-ignored; pass ROOT=... if the
# files are elsewhere) and target/release/vpcemu-rs.
set -e
cd "$(dirname "$0")/.."
OUT=${1:?usage: stock-tour.sh OUTDIR}
mkdir -p "$OUT"
B=${B:-target/release/vpcemu-rs}
ROOTARG=()
[ -n "$ROOT" ] && ROOTARG=(--root "$ROOT")
python3 tools/make_scene.py "$OUT/scene.ppm"
echo hello > "$OUT/hello.txt"
python3 tools/mkfat32.py "$OUT/card.img" HELLO.TXT="$OUT/hello.txt" > /dev/null
names=(photo video playback settings games music)
for i in 0 1 2 3 4 5; do
  K=()
  t=2.6
  for ((j = 0; j < i; j++)); do K+=(--key "$t:DOWN:0.4"); t=$(echo "$t + 1.2" | bc); done
  K+=(--key "$(echo "$t + 0.6" | bc):SHUTTER:0.4")
  T=$(echo "$t + 3.5" | bc)
  [ "$i" = 0 ] && T=5.5
  $B stock "${ROOTARG[@]}" --seconds "$(echo "$T + 0.5" | bc)" "${K[@]}" --sd "$OUT/card.img" --sensors --dvp --scene "$OUT/scene.ppm" \
     --shot "$(echo "$t + 0.3" | bc):$OUT/sel-${names[$i]}.png" --shot "$T:$OUT/${names[$i]}.png" 2> "$OUT/${names[$i]}.log" || true
  grep -E "power-off|emulated seconds" "$OUT/${names[$i]}.log" | tail -1 | cut -c1-160
done
$B stock "${ROOTARG[@]}" --seconds 3.2 --shot 3:"$OUT/menu.png" 2> /dev/null || true
python3 tools/montage.py "$OUT/tour.png" 4 "$OUT/menu.png" "$OUT"/photo.png "$OUT"/video.png "$OUT"/playback.png "$OUT"/settings.png "$OUT"/games.png "$OUT"/music.png
