#!/bin/bash
# Copy what the page runs and offers into web/assets/ (git-ignored): the programs, as `cargo vpc build` and `make -C doom/image` left them,
# a video clip that starts the camera application, made here, and for the stock firmware (?prog=stock) this camera's flash dump.
#   copy-assets.sh          what is there (the demo of images/ if it was not built), and says what is not
#   copy-assets.sh --all    a missing one is an error: for the published page and the checks
set -eu
cd "$(dirname "$0")"
rm -rf web/assets; mkdir -p web/assets
missing=()
for file in ../rust-sdk/{example/build/hello,demo/build/demo,camera-app/build/camera,drive/build/drive,windup/build/windup}.elf \
    ../rust-sdk/{pagaille/build/pagaille,pd1000/build/pd1000,panorama/build/panorama,face-remix/build/face-remix,bracket/build/bracket,compositor/build/compositor}.elf \
    ../rust-sdk/devices/build/{devices,media}.elf ../doom/image/build/{doom.elf,doom1.wad}; do
    if [ -f "$file" ]; then cp "$file" web/assets/; else missing+=("${file#../}"); fi
done
if [ "${1:-}" = --all ] && [ ${#missing[@]} -gt 0 ]; then echo "not built: ${missing[*]}" >&2; exit 1; fi
[ -f web/assets/demo.elf ] || cp ../images/demo.elf web/assets/
# the card needs both: a program started from the application comes back to camera.elf (rust-sdk/kernel/README.md)
[ ! -f web/assets/camera.elf ] || python3 ../tools/mkcodelaunch.py web/assets/MOV00001.AVI web/assets/camera.elf --on-play > /dev/null
cp ../dumps/stock-flash.bin web/assets/
# what stands in front of the two lenses of Face Remix: portraits in the public domain (its README)
cp ../rust-sdk/face-remix/scenes/{hopper,collins}.png web/assets/
ls -l web/assets
[ ${#missing[@]} = 0 ] || echo "not built, so not in the page (cargo vpc build; make -C doom/image): ${missing[*]}"
