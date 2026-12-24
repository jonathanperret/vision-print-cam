#!/bin/bash
# Copy what the page runs into web/assets/ (git-ignored): the committed .APX files, and for the stock firmware (?prog=stock) this
# camera's flash dump and BootROM. To see a local build of a program in the page, make it, then run this again (the committed
# files are where `make` puts them, except doom/image/DOOM.APX: see the README beside it).
set -eu
cd "$(dirname "$0")"
rm -rf web/assets; mkdir -p web/assets
cp ../doom/image/DOOM.APX ../rust-sdk/example/build/HELLO.APX ../rust-sdk/demo/build/DEMO.APX ../rust-sdk/pd1000/build/PD1000.APX \
   ../rust-sdk/drive/build/DRIVE.APX ../rust-sdk/windup/build/WINDUP.APX ../dumps/stock-flash.bin ../dumps/bootrom.bin web/assets/
ls -l web/assets
