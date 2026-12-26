#!/bin/sh
# Run one built test in the emulator (emu/target/release/vpcemu).
#
#   run.sh NAME ORIGIN [vpcemu options...]
#
# Loads build/NAME.code.bin at ORIGIN, build/NAME.words.bin at ORIGIN+0x2000,
# build/NAME.bytes.bin at ORIGIN+0x2800 and build/NAME.vec.bin at 0x50 (when not
# empty), enters at the ELF's entry point (_start). Other options are given to vpcemu as they are, for
# example --seconds 3 or --key 1:UP:0.1. Run build.sh NAME ORIGIN first.
set -e
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
name=$1
org=$(printf '%d' "$2")
shift 2
b="$here/build"
set -- "$@"
entry=$(or1k-elf-readelf -h "$b/$name.elf" | awk '/Entry point/ {print $NF}')
args="--ram $(printf '%x' "$org"):$b/$name.code.bin --entry ${entry#0x}"
[ -s "$b/$name.words.bin" ] && args="$args --ram $(printf '%x' $((org + 0x2000))):$b/$name.words.bin"
[ -s "$b/$name.bytes.bin" ] && args="$args --ram $(printf '%x' $((org + 0x2800))):$b/$name.bytes.bin"
[ -s "$b/$name.vec.bin" ] && args="$args --ram 50:$b/$name.vec.bin"
# shellcheck disable=SC2086
exec "$root/emu/target/release/vpcemu" $args "$@"
