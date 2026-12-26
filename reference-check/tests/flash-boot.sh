#!/bin/sh
# Builds build/flashimg.bin from stage.S, hdrcode.S and fmain.S. Extra argument: assembler options for stage.S.
set -e
cd "$(dirname "$0")"; mkdir -p build
A="or1k-elf-as -I ."
R="or1k-elf-objcopy -O binary --reverse-bytes=4"
$A "$@" -o build/stage.o stage.S
or1k-elf-ld -Ttext=0 -o build/stage.big build/stage.o
$R -j .text build/stage.big build/stage.bin
$A -o build/hdrcode.o hdrcode.S
or1k-elf-ld -Ttext=0x4a4c -o build/hdrcode.big build/hdrcode.o
$R -j .text build/hdrcode.big build/hdrcode.bin
$A -o build/fmain.o fmain.S; $A -o build/lib.o lib.S; $A -o build/gfx.o gfx.S
or1k-elf-ld -Ttext=0x02000000 --section-start=.words=0x02002000 --section-start=.bytes=0x02003000 -o build/fmain.big build/fmain.o build/lib.o build/gfx.o
$R -j .text build/fmain.big build/fmain.code
$R -j .words build/fmain.big build/fmain.words
or1k-elf-objcopy -O binary -j .bytes build/fmain.big build/fmain.bytes
python3 -I -c "
r=lambda n:open('build/fmain.'+n,'rb').read()
c,w,b=r('code'),r('words'),r('bytes'); assert len(c)<=0x2000 and len(w)<=0x1000
open('build/fmain.bin','wb').write(c+bytes(0x2000-len(c))+w+bytes(0x1000-len(w))+b)"
python3 -I mkflash.py build/flashimg.bin build/hdrcode.bin build/stage.bin build/fmain.bin
