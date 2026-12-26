#!/bin/bash
# Copy what the page runs and offers into web/assets/ (git-ignored): the programs, as `cargo vpc build` and `make -C doom/image` left them,
# a video clip that starts the launcher made here, and for the stock firmware (?prog=stock) this camera's flash dump, BootROM and the BootROM's hidden first KiB.
#   copy-assets.sh          what is there (the demo of images/ if it was not built), and says what is not
#   copy-assets.sh --all    a missing one is an error: for the published page and the checks
set -eu
cd "$(dirname "$0")"
rm -rf web/assets; mkdir -p web/assets
missing=()
for file in ../rust-sdk/{example/build/hello,demo/build/demo,camera-app/build/camera,launcher/build/launcher,drive/build/drive,windup/build/windup}.elf \
    ../rust-sdk/{pagaille/build/pagaille,pd1000/build/pd1000,bracket/build/bracket,compositor/build/compositor,keymeasure/build/keys}.elf \
    ../rust-sdk/devices/build/{devices,media}.elf ../doom/image/build/doom.{elf,wad}; do
    if [ -f "$file" ]; then cp "$file" web/assets/; else missing+=("${file#../}"); fi
done
if [ "${1:-}" = --all ] && [ ${#missing[@]} -gt 0 ]; then echo "not built: ${missing[*]}" >&2; exit 1; fi
[ -f web/assets/demo.elf ] || cp ../images/demo.elf web/assets/
# of the same build as launcher.elf: the card needs both (rust-sdk/launcher/README.md)
[ ! -f web/assets/launcher.elf ] || python3 ../re/video/mkcodelaunch.py web/assets/MOV00001.AVI web/assets/launcher.elf --on-play > /dev/null
cp ../dumps/stock-flash.bin ../dumps/bootrom.bin ../re/bootrom-hidden/bootrom-hidden.bin web/assets/
ls -l web/assets
[ ${#missing[@]} = 0 ] || echo "not built, so not in the page (cargo vpc build; make -C doom/image): ${missing[*]}"
