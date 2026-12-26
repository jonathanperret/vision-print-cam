#!/bin/sh
# run.sh NAME [emulator options]: build and run
cd "$(dirname "$0")"
n=$1; shift
./build.sh $n || exit 1
exec ../../emu/target/release/vpcemu build/$n.elf "$@"
