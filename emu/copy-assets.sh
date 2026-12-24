#!/bin/bash
# Copy what the page runs into web/assets/ (git-ignored): the committed .elf files, and for the stock firmware (?prog=stock) this
# camera's flash dump and BootROM. To see a local build of a program in the page, build it, then run this again (the committed
# files are where the build puts them, except doom/image/doom.elf and doom.wad: see the README beside it).
set -eu
cd "$(dirname "$0")"
rm -rf web/assets; mkdir -p web/assets
cp ../doom/image/doom.elf ../doom/image/doom.wad ../rust-sdk/example/build/hello.elf ../rust-sdk/demo/build/demo.elf ../rust-sdk/pd1000/build/pd1000.elf \
   ../rust-sdk/drive/build/drive.elf ../rust-sdk/windup/build/windup.elf ../rust-sdk/pagaille/build/pagaille.elf ../rust-sdk/camera-app/build/camera.elf \
   ../dumps/stock-flash.bin ../dumps/bootrom.bin web/assets/
ls -l web/assets
