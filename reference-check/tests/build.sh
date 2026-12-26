#!/bin/sh
# Build one test program the way docs/hardware/soc/programs.md says to.
#
#   build.sh NAME ORIGIN
#
# NAME.S is assembled with or1k-elf-as (binutils 2.42, .nodelay) and linked as:
#   .text   at ORIGIN          -> NAME.code.bin   (words byte-reversed)
#   .words  at ORIGIN+0x2000    -> NAME.words.bin  (words byte-reversed)
#   .bytes  at ORIGIN+0x2800   -> NAME.bytes.bin  (bytes as they are)
#   .vec    at 0x50            -> NAME.vec.bin    (words byte-reversed; the
#                                  interrupt stub of vector 0x50, with the
#                                  vector base 0; empty when unused)
# ORIGIN is hex (0x3000: on-chip RAM; 0x02000000: the RAM chip).
# Output goes to build/ next to this script; run.sh loads the pieces.
set -e
here=$(cd "$(dirname "$0")" && pwd)
name=$1
org=$(printf '%d' "$2")
out="$here/build"
mkdir -p "$out"
cd "$out"
or1k-elf-as -I "$here/lib" -o "$name.o" "$here/$name.S"
# ld reads these numbers as hex, so they are passed as 0x... strings
or1k-elf-ld -Ttext="$(printf '0x%x' "$org")" \
    --section-start=.words="$(printf '0x%x' $((org + 0x2000)))" \
    --section-start=.bytes="$(printf '0x%x' $((org + 0x2800)))" \
    --section-start=.vec=0x50 \
    -o "$name.elf" "$name.o"
or1k-elf-objcopy -O binary -j .text  --reverse-bytes=4 "$name.elf" "$name.code.bin"
or1k-elf-objcopy -O binary -j .words --reverse-bytes=4 "$name.elf" "$name.words.bin" 2>/dev/null || : > "$name.words.bin"
or1k-elf-objcopy -O binary -j .bytes                   "$name.elf" "$name.bytes.bin" 2>/dev/null || : > "$name.bytes.bin"
or1k-elf-objcopy -O binary -j .vec   --reverse-bytes=4 "$name.elf" "$name.vec.bin"   2>/dev/null || : > "$name.vec.bin"
printf 'built %s: code %s bytes at 0x%x\n' "$name" "$(wc -c < "$name.code.bin")" "$org"
