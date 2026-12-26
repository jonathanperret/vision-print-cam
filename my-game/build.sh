#!/bin/sh
# Build game.bin (loaded at 0x02000000 in RAM) and run it in the emulator.
# Needs binutils-or1k-elf (apt install binutils-or1k-elf) and emu/target/release/vpcemu.
set -e
cd "$(dirname "$0")"
or1k-elf-as -o game.o game.S
or1k-elf-ld -Ttext=0x02000000 -o game.elf game.o
or1k-elf-objcopy -O binary --reverse-bytes=4 game.elf game.bin
../emu/target/release/vpcemu --ram 2000000:game.bin --entry 2000000 --seconds 4 --shot 3:shot.png
