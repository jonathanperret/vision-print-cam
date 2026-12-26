#!/bin/bash
# Copy what the page runs into web/assets/ (git-ignored): the programs of images/, and for the stock firmware (?prog=stock) this
# camera's flash dump and BootROM. To see a local build of a program in the page: `cargo vpc publish NAME`, then this again
# (doom/image/doom.elf and doom.wad: see the README beside them).
set -eu
cd "$(dirname "$0")"
rm -rf web/assets; mkdir -p web/assets
cp ../doom/image/doom.elf ../doom/image/doom.wad ../images/hello.elf ../images/demo.elf ../rust-sdk/pd1000/build/pd1000.elf \
   ../images/drive.elf ../images/windup.elf ../images/pagaille.elf ../images/camera.elf \
   ../dumps/stock-flash.bin ../dumps/bootrom.bin web/assets/
ls -l web/assets
