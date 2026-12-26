#!/bin/sh
# Build sound.S as the reference's programs.md says (binutils 2.42, big endian then turned).
set -e
cd "$(dirname "$0")"
or1k-elf-as -o sound.o sound.S
or1k-elf-ld -Ttext=0x02000000 --section-start=.bytes=0x02001000 -o sound.elf sound.o
or1k-elf-objcopy -O binary -j .text --reverse-bytes=4 sound.elf code.bin
or1k-elf-objcopy -O binary -j .bytes sound.elf bytes.bin
ls -l code.bin bytes.bin
