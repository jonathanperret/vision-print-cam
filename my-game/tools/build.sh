#!/bin/sh
# Builds snake.S into code.bin (0x02000000) and bytes.bin (0x02008000), then runs the emulator if asked.
set -e
cd "$(dirname "$0")/.."
mkdir -p build
or1k-elf-as -o build/$1.o $1.S
or1k-elf-ld -Ttext=0x02000000 --section-start=.bytes=0x02008000 -o build/$1.elf build/$1.o
or1k-elf-objcopy -O binary -j .text --reverse-bytes=4 build/$1.elf build/code.bin
or1k-elf-objcopy -O binary -j .bytes build/$1.elf build/bytes.bin
ls -l build/code.bin build/bytes.bin
