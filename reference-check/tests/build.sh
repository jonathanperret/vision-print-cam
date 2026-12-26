#!/bin/sh
# build.sh NAME : NAME.S + lib.S -> build/NAME.{code,words,bytes} and build/NAME.elf (soc/programs.md)
set -e
cd "$(dirname "$0")"
mkdir -p build
T=build/$1
or1k-elf-as -I . -o $T.o $1.S
or1k-elf-as -I . -o build/lib.o lib.S
or1k-elf-as -I . -o build/gfx.o gfx.S
or1k-elf-ld -Ttext=0x02000000 --section-start=.words=0x02010000 --section-start=.bytes=0x02020000 -o $T.big $T.o build/lib.o build/gfx.o
: > $T.words; : > $T.bytes
or1k-elf-objcopy -O binary -j .text --reverse-bytes=4 $T.big $T.code
if or1k-elf-objdump -h $T.big | grep -q ' \.words'; then or1k-elf-objcopy -O binary -j .words --reverse-bytes=4 $T.big $T.words; fi
if or1k-elf-objdump -h $T.big | grep -q ' \.bytes'; then or1k-elf-objcopy -O binary -j .bytes $T.big $T.bytes; fi
python3 mkelf.py $T $(or1k-elf-nm $T.big | awk '$3=="_start"{print $1}')
