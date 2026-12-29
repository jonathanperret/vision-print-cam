#!/bin/bash
# Each example once in the emulator, a few seconds, to see that it does what its first lines say; check.py says so. The library itself is tested in ../devices.
#   cargo vpc build screen keys sound photo print files webcam webcam-disk faster, then ./run_emu_checks.sh. Output in emu-out/. Host only.
# A new example: a [[bin]] in Cargo.toml, a session here, what must come of it in check.py, a line in README.md.
set -eu
cd "$(dirname "$0")"
rm -rf emu-out; mkdir -p emu-out
ROOT=../..
run() {     # EXAMPLE SECONDS OPTIONS..
    local name=$1 seconds=$2; shift 2
    $ROOT/emu/target/release/vpcemu build/"$name".elf --te-ms 16.7 --seconds "$seconds" "$@" > emu-out/"$name".log 2>&1 || true
}
python3 $ROOT/emu/tools/mkfat32.py emu-out/card.img HELLO.TXT=@x > /dev/null
run screen 2.5 --shot 1.2:emu-out/screen-1.png --shot 2.2:emu-out/screen-2.png &
run keys 3 --key 1.2:UP:0.2 --key 1.8:DOWN:0.8 --key 2:PRINT:0.4 --shot 2.3:emu-out/keys.png &
run sound 5.5 --key 1:SHUTTER:0.1 --key 2:PRINT:0.1 --key 4:M:0.8 --wav emu-out/sound.wav &
run photo 3.2 --sensors --dvp --sd emu-out/card.img --sd-out emu-out/photo-card.img --key 2.5:SHUTTER:0.1 --shot 2.4:emu-out/photo.png &
run print 2.9 --adc1 812 --paper-sensor present --key 1.2:PRINT:0.1 --paper emu-out/paper.png &
run files 2.5 --sd emu-out/card.img --sd-out emu-out/files-card.img --key 1:SHUTTER:0.1 --key 1.7:SHUTTER:0.1 &
run webcam 3.5 --sensors --dvp --usb emu-out/usb &
run webcam-disk 6 --sensors --dvp --sd emu-out/card.img --usb emu-out/usb-both --usb-reader --usb-reader-blocks 2048 --usb-video 1.5 &
run faster 5 --key 1.5:SHUTTER:0.1 --key 2.3:POWER:2.4 --wav emu-out/faster.wav &
wait
python3 check.py
