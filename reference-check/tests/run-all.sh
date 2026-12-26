#!/bin/sh
# Needs binutils-or1k-elf, python3 with Pillow, and the emulator built (cd emu && cargo build --release).
# Runs every test; screenshots and other output go to build/.
cd "$(dirname "$0")"; mkdir -p build build/usb
E=../../emu/target/release/vpcemu
python3 gen_inputs.py; python3 gen_jpeg.py
python3 ../../emu/tools/mkfat32.py build/card.img hello.txt=hello.S >/dev/null
t() { n=$1; shift; echo "=== $n"; ./run.sh $n "$@" 2>&1 | grep -E '^\[uart|REFUSED|EXCEPTION|expired|CPU stops|usb host|released'; }
t hello --seconds 0.5
t screen --seconds 1.5 --shot 1.4:build/screen.png
t irq --seconds 3
t timerpoll --seconds 0.5
t timerpoll --seconds 0.5 --timer3
t except --seconds 0.5
t wdt --seconds 4
K=""; for k in 0.2:UP 0.4:DOWN 0.6:SHUTTER 0.8:BACK 1.0:M 1.2:PRINT 1.4:POWER; do K="$K --key $k:0.1"; done
t keys --seconds 2 $K --key 1.7:PRINT:0.2 --key 1.7:DOWN:0.2
t power --seconds 6
t flash --seconds 2 --allow-flash-writes
t sd --seconds 1 --sd build/card.img
t copy --seconds 1
t compo --seconds 3 --shot 1.0:build/c1.png --shot 1.6:build/c2.png --shot 2.9:build/c3.png
t te --seconds 1
t audio --seconds 1 --wav build/out.wav
t camera --seconds 2 --sensors --dvp --scene build/scene.ppm --shot 1.9:build/cam.png
t jpeg --seconds 2 --ram 02200000:build/test.jpg --ram 02210000:build/dec_tables.bin --ram 02211000:build/enc_tables.bin \
  --ram 02212000:build/enc_codes.bin --shot 1.9:build/jpg.png --dump 02180000:8192:build/enc_out.jpg
t usb --seconds 1.5 --usb build/usb
t printer --seconds 6 --paper-sensor present --adc1 812 --paper build/paper.png --head-log build/head.log
t icache --seconds 0.2 --cache-contents
echo "=== flash boot"; ./flash-boot.sh && $E --flash build/flashimg.bin --seconds 1 --shot 0.9:build/flash.png 2>&1 | grep -E '^\[uart|BootROM|RAM chip is'
echo "=== card boot"; python3 -I -c "open('build/boot.card','wb').write(open('build/flashimg.bin','rb').read()[:1<<20]+bytes(7<<20))"
$E --no-flash --sd build/boot.card --seconds 1 2>&1 | grep -E '^\[uart|BootROM|RAM chip is'
