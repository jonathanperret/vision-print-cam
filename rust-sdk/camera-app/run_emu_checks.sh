#!/bin/bash
# The camera application in the emulator, in forty sessions at once; about a minute. Host only: no USB, no camera.
#   (cd ../../emu && cargo build --release -p vpcemu) && ./run_emu_checks.sh
#   photo   from pins the stock firmware has not set up: photos saved (the keys answer meanwhile, shots in a row), printing switched on, one saved and printed, the other lens
#   hot     printing on in the settings file; a print stopped when the head gets hot.
#   stop    a print stopped with BACK: the paper still fed out
#   idle    saver and power-off both at one minute, left alone: off. With a computer on USB (plugged): dark, but on
#   standby turned off with POWER while a computer is on USB: the computer keeps the camera; POWER again restarts it
#   usb     the card as a disk of the emulator's computer: read, written, ejected; back to the menu
#   hold    UP and DOWN held: the zoom to its end and one step back, the zoom's marks; a date set with held keys
#   play    two photos, then Play back: the older one deleted after asking, the other printed
#   video   a film recorded with sound, the exposure changed, then played back and deleted
#   format  a card with a file on it formatted from the settings: asked first, the settings saved again
#   webcam  pictures and sound to the emulator's computer, the other lens, BACK to the menu
#   resume  a film paused and resumed: the speaker gets the film's samples and no others
#   seek, cut  a film gone through with UP and DOWN, with and without an index: sound and picture at the places said
#   auto, auto-skip, auto-broken  APPS/autostart.elf (in other letters) started in place of the menu, and not again when it is left; not
#           with PRINT held; a damaged one refused on the Applications page
#   auto-power  POWER held from the second given to PRINT on: the program starts all the same, and that press does not end it
#   thm     a photo, a film recorded and played, the photo printed: one bad reading of the head's temperature is read again; printed
#           once more with the reading staying bad: stopped, said so, and the log on the card
#   apps, home  Applications: a damaged program refused, the demo started and left: back to the camera, or to the launcher without camera.elf
#   hidden  a program named .hidden: shown by its keys only, started, left; a file that is none stays out
#   bare, flash  a card with only the demo: a restart when it is left; started as from the flash: camera.elf listed, the same restart
#   again   the application in a flash image, started by the starter: back from a program without a restart, the message on the screen meanwhile
#   films, short  a film with no picture and a file that is none; a recording that ends before its first picture
#   clock  the Horloge page: the alarm set for the next morning
#   warn  a program chosen an hour before the alarm: asked first; BACK stays, SHUTTER twice starts it
#   armedoff  unused for a minute with an alarm set: off all the same
#   woken, rebooted  started just after the alarm's time: rings; after it was stopped: does not
#   alarmwake, stale  five minutes after: rings if the chip's alarm switched the camera on (no key, from a flash image), else not
#   ring, stopalarm, unanswered  an alarm a minute ahead: snoozed with a key; stopped, its ticket printed; left alone, snoozing by itself
#   hdr     M held on the Photo page: HDR on; two HDR photos in a row, one zoomed, M pressed still the other lens, HDR off again, a photo;
#           the setting's row. hdr-print: one from the settings file, printed
#   keys    Settings, Calibrate keys, on three cameras, then Sunday Drive and DOOM with what it wrote (tests/keys.py)
#   nocard  no card: the menu, the settings, the language; a photo refused; a message; power off
# The sensors, the paper and the card are the emulator's invented models. Output in emu-out/, screen pictures included.
set -eu
cd "$(dirname "$0")"
rm -rf emu-out; mkdir -p emu-out
ROOT=../..
rustc --edition 2024 --test -O src/order.rs -o emu-out/order-test 2> emu-out/order.txt && emu-out/order-test >> emu-out/order.txt 2>&1 || { echo 'PROBLEM: src/order.rs'; tail -8 emu-out/order.txt; }
PAGE=$($ROOT/tools/vpc/target/release/vpc symbol camera printer4PAGE)
python3 ../pd1000/tools/gen_scene.py busy emu-out/busy.pgm
printf 'print=1\nstamp=1\ndensity=3\n' > emu-out/print.cfg
python3 $ROOT/emu/tools/mkfat32.py emu-out/card.img > /dev/null
printf 'saver=1\noff=1\n' > emu-out/idle.cfg
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-idle.img CAMERA.CFG=emu-out/idle.cfg > /dev/null
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-hot.img CAMERA.CFG=emu-out/print.cfg > /dev/null
EMU="$ROOT/emu/target/release/vpcemu build/camera.elf --timer3 --te-ms 16.7 --sensors --dvp --scene emu-out/busy.pgm --adc1 812 -v"

VPCEMU_HEAD=emu-out/photo.head $EMU --paper-sensor present --sd emu-out/card.img --sd-out emu-out/card-after.img \
    --key 3:SHUTTER:0.2 --key 4:SHUTTER:0.2 --key 4.6:SHUTTER:0.2 --key 5:UP:0.2 --key 7.5:SHUTTER:0.2 --key 9:PRINT:0.2 --key 12:SHUTTER:0.2 --key 33:M:0.2 --key 36:BACK:0.2 --seconds 38 \
    --shot 2.5:emu-out/menu.png --shot 5.5:emu-out/photo.png --shot 4.9:emu-out/saving.png --shot 8.2:emu-out/held.png --shot 16:emu-out/printing.png \
    --shot 29.3:emu-out/torn.png --shot 35.5:emu-out/selfie.png --dump "$PAGE:30000:emu-out/page.raw" --paper emu-out/paper.png > emu-out/photo.log 2>&1 || true &
$EMU --paper-sensor present --sd emu-out/card-hot.img --sd-out emu-out/card-hot-after.img \
    --key 3:SHUTTER:0.2 --key 6:SHUTTER:0.2 --adc1-at 8.5:400 --seconds 11 --shot 10.5:emu-out/hot.png > emu-out/hot.log 2>&1 || true &
$EMU --key 3:DOWN:0.1 --key 3.2:DOWN:0.1 --key 3.4:DOWN:0.1 --key 3.6:DOWN:0.1 --key 3.8:DOWN:0.1 --key 4:SHUTTER:0.2 --key 5:DOWN:0.2 --key 6:SHUTTER:0.2 --key 7:DOWN:0.2 --key 8:SHUTTER:0.2 --key 9:BACK:0.2 \
    --key 9.4:UP:0.1 --key 9.8:UP:0.1 --key 10.2:UP:0.1 --key 10.6:UP:0.1 --key 10.8:UP:0.1 --key 11:SHUTTER:0.2 --key 14:SHUTTER:0.2 --key 17:POWER:3.8 --seconds 22 \
    --shot 4.6:emu-out/settings.png --shot 6.6:emu-out/popup.png --shot 8.6:emu-out/settings-en.png --shot 15.5:emu-out/nocard.png \
    > emu-out/nocard.log 2>&1 || true &
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-stop.img CAMERA.CFG=emu-out/print.cfg > /dev/null
$EMU --paper-sensor present --sd emu-out/card-stop.img --key 3:SHUTTER:0.2 --key 5:SHUTTER:0.2 --key 11:BACK:0.3 --seconds 15 --shot 10.5:emu-out/uncovering.png \
    > emu-out/stop.log 2>&1 || true &
cp emu-out/card.img emu-out/card-hold.img
$EMU --sd emu-out/card-hold.img --key 3:SHUTTER:0.2 --key 5:UP:1.6 --key 8:UP:4 --key 13:DOWN:0.2 --key 15:BACK:0.2 \
    --key 15.3:DOWN:0.1 --key 15.7:DOWN:0.1 --key 16.1:DOWN:0.1 --key 16.5:DOWN:0.1 --key 16.75:DOWN:0.1 --key 17:SHUTTER:0.2 --key 17.6:UP:0.1 --key 18:UP:0.1 --key 18.5:UP:0.1 --key 19:UP:0.2 --key 20:SHUTTER:0.2 --key 21:UP:1.5 --key 23:SHUTTER:0.2 \
    --key 24:DOWN:0.2 --key 25:SHUTTER:0.2 --key 26:SHUTTER:0.2 --key 27:SHUTTER:0.2 --key 28:SHUTTER:0.2 --key 29:SHUTTER:0.2 --seconds 31 \
    --shot 5.7:emu-out/zoom-start.png --shot 6.3:emu-out/zooming.png --shot 11.9:emu-out/zoomed.png --shot 13.95:emu-out/zoom-fading.png --shot 14.6:emu-out/zoom-after.png --shot 22.8:emu-out/date.png > emu-out/hold.log 2>&1 || true &
cp emu-out/card.img emu-out/card-usb.img
$EMU --sd emu-out/card-usb.img --usb emu-out/usb-disk --usb-reader --key 3:DOWN:0.1 --key 3.4:DOWN:0.1 --key 3.8:DOWN:0.1 --key 4.2:DOWN:0.1 --key 4.6:DOWN:0.1 --key 5:DOWN:0.1 --key 5.3:SHUTTER:0.2 --key 5.7:SHUTTER:0.2 --seconds 14 \
    --shot 3.5:emu-out/menu-usb.png --shot 5.6:emu-out/computer.png --shot 6.4:emu-out/usb.png --shot 13.5:emu-out/usb-over.png > emu-out/usb.log 2>&1 || true &
cp emu-out/card.img emu-out/card-play.img
$EMU --paper-sensor present --sd emu-out/card-play.img --key 3:SHUTTER:0.2 --key 5:SHUTTER:0.2 --key 6:SHUTTER:0.2 --key 7.5:BACK:0.2 \
    --key 8.1:DOWN:0.1 --key 8.5:DOWN:0.1 --key 9:SHUTTER:0.2 --key 11:DOWN:0.2 --key 12:M:0.2 --key 13:UP:0.2 --key 14:SHUTTER:0.2 --key 15.3:SHUTTER:0.2 --key 16:PRINT:0.2 \
    --key 37:BACK:0.2 --seconds 39 --shot 10.5:emu-out/play.png --shot 12.7:emu-out/delete.png --shot 15.5:emu-out/deleted.png \
    --shot 22:emu-out/play-printing.png --shot 33:emu-out/play-torn.png > emu-out/play.log 2>&1 || true &
cp emu-out/card.img emu-out/card-video.img
$EMU --dvp-ms 83 --sd emu-out/card-video.img --sd-out emu-out/card-video-after.img --key 3:DOWN:0.1 --key 3.5:SHUTTER:0.2 --key 6:UP:0.2 \
    --key 9:SHUTTER:0.2 --key 13:SHUTTER:0.2 --key 15:BACK:0.2 --key 15.6:DOWN:0.2 --key 16.2:SHUTTER:0.2 --key 18:SHUTTER:0.2 \
    --key 23:M:0.2 --key 24:UP:0.2 --key 25:SHUTTER:0.2 --key 26:BACK:0.2 --seconds 28 --shot 5.5:emu-out/video.png --shot 6.5:emu-out/exposure.png \
    --shot 11.5:emu-out/recording.png --shot 17.5:emu-out/play-film.png --shot 19.5:emu-out/playing.png --shot 27.5:emu-out/menu4.png > emu-out/video.log 2>&1 || true &
cp emu-out/card.img emu-out/card-webcam.img
$EMU --sd emu-out/card-webcam.img --usb emu-out/webcam --usb-reader --key 3:DOWN:0.1 --key 3.4:DOWN:0.1 --key 3.8:DOWN:0.1 --key 4.2:DOWN:0.1 --key 4.6:DOWN:0.1 --key 5:DOWN:0.1 --key 5.3:SHUTTER:0.2 --key 5.5:DOWN:0.1 --key 5.8:SHUTTER:0.2 \
    --key 7.95:M:0.1 --key 8.7:BACK:0.2 --seconds 13 --shot 7.9:emu-out/webcam.png --shot 12.5:emu-out/webcam-over.png > emu-out/webcam.log 2>&1 || true &
cp emu-out/card.img emu-out/card-thm.img
# (five bad readings of 16 ms: a line takes about 30 ms, and one window alone is met or missed by chance)
$EMU --dvp-ms 83 --paper-sensor present --sd emu-out/card-thm.img --sd-out emu-out/card-thm-after.img --key 3:SHUTTER:0.2 --key 5:SHUTTER:0.2 \
    --key 6.5:BACK:0.2 --key 7:DOWN:0.1 --key 7.5:SHUTTER:0.2 --key 9:SHUTTER:0.2 --key 12:SHUTTER:0.2 --key 14:BACK:0.2 --key 15:DOWN:0.1 --key 15.6:SHUTTER:0.2 \
    --key 17:SHUTTER:0.2 --key 22:DOWN:0.2 --key 23:PRINT:0.2 --adc1-at 30:1023 --adc1-at 30.016:812 --adc1-at 31.021:1023 --adc1-at 31.037:812 --adc1-at 32.01:1023 --adc1-at 32.026:812 --adc1-at 33.007:1023 --adc1-at 33.023:812 --adc1-at 34.019:1023 --adc1-at 34.035:812 --key 45:PRINT:0.2 --adc1-at 50:1023 --seconds 56 \
    --shot 55:emu-out/thm.png > emu-out/thm.log 2>&1 || true &
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-format.img PHOTO/PHO00007.JPG=@old > /dev/null
$EMU --sd emu-out/card-format.img --sd-out emu-out/card-format-after.img --key 3:DOWN:0.1 --key 3.3:DOWN:0.1 --key 3.6:DOWN:0.1 --key 3.9:DOWN:0.1 --key 4.1:DOWN:0.1 --key 4.3:SHUTTER:0.2 \
    --key 5:UP:0.1 --key 5.5:UP:0.1 --key 6:SHUTTER:0.2 --key 7:UP:0.1 --key 8:SHUTTER:0.2 --key 10:BACK:0.2 --key 10.4:UP:0.1 --key 10.6:UP:0.1 --key 10.8:UP:0.1 --key 11.2:SHUTTER:0.2 --seconds 14 \
    --shot 7.5:emu-out/format-ask.png --shot 9.5:emu-out/formatted.png > emu-out/format.log 2>&1 || true &
python3 ../apx/tools/check_resume.py make emu-out/resume.avi
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-resume.img VIDEO/MOV00001.AVI=emu-out/resume.avi > /dev/null
$EMU --sd emu-out/card-resume.img --wav emu-out/resume.wav --key 3:DOWN:0.1 --key 3.4:DOWN:0.1 --key 3.9:SHUTTER:0.2 --key 5:SHUTTER:0.2 \
    --key 6:SHUTTER:0.1 --key 6.4:SHUTTER:0.1 --key 7.1:SHUTTER:0.1 --key 7.5:SHUTTER:0.1 --key 7.93:SHUTTER:0.1 --key 8.4:SHUTTER:0.1 \
    --key 8.77:SHUTTER:0.1 --key 9.2:SHUTTER:0.1 --seconds 13 > emu-out/resume.log 2>&1 || true &
# a film of 30 s, with an index and as a recording cut off (no index, no length): jumps, keys held to both ends, while paused
for film in seek cut; do
    python3 ../apx/tools/check_resume.py make emu-out/$film.avi 30 $([ $film = seek ] || echo cut)
    python3 $ROOT/emu/tools/mkfat32.py emu-out/card-$film.img VIDEO/MOV00001.AVI=emu-out/$film.avi > /dev/null
    $EMU --sd emu-out/card-$film.img --wav emu-out/$film.wav --key 3:DOWN:0.1 --key 3.4:DOWN:0.1 --key 3.9:SHUTTER:0.2 --key 5:SHUTTER:0.2 \
        --key 7:UP:0.2 --key 9:UP:1.5 --key 12:DOWN:5 --key 19:SHUTTER:0.2 --key 20:UP:0.2 --key 23:SHUTTER:0.2 --key 25:UP:5 --seconds 33 \
        --shot 22:emu-out/$film-paused.png --shot 6.5:emu-out/$film-playing.png > emu-out/$film.log 2>&1 || true &
done
# Applications: a damaged program refused, one started, left with POWER held: the camera comes back. Without camera.elf on the card, the launcher does.
head -c 100000 ../demo/build/demo.elf > emu-out/broken.elf
APPS="APPS/demo.elf=../demo/build/demo.elf APPS/broken.elf=emu-out/broken.elf APPS/launcher.elf=../launcher/build/launcher.elf"
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-apps.img APPS/camera.elf=build/camera.elf $APPS > /dev/null
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-home.img $APPS > /dev/null
for card in apps home; do
    $EMU --sd emu-out/card-$card.img --key 3:DOWN:0.1 --key 3.4:DOWN:0.1 --key 3.8:DOWN:0.1 --key 4.3:SHUTTER:0.2 --key 6:SHUTTER:0.2 --key 8:DOWN:0.2 \
        --key 9.5:SHUTTER:0.2 --key 15:POWER:4 --key 25:SHUTTER:0.2 --key 27:BACK:0.2 --key 28:POWER:3.8 --seconds 34 \
        --shot 5.5:emu-out/$card.png --shot 7:emu-out/$card-broken.png --shot 23:emu-out/$card-back.png > emu-out/$card.log 2>&1 || true &
done
printf 'no program\n' > emu-out/none.hidden
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-hidden.img APPS/camera.elf=build/camera.elf APPS/keys.elf=../keymeasure/build/keys.elf APPS/demo.hidden=../demo/build/demo.elf \
    APPS/none.hidden=emu-out/none.hidden > /dev/null
$EMU --sd emu-out/card-hidden.img --key 3:DOWN:0.1 --key 3.4:DOWN:0.1 --key 3.8:DOWN:0.1 --key 4.3:SHUTTER:0.2 --key 6:UP:0.1 --key 6.3:UP:0.1 --key 6.6:DOWN:0.1 --key 6.9:DOWN:0.1 \
    --key 7.2:UP:0.1 --key 7.5:DOWN:0.1 --key 7.8:UP:0.1 --key 8.1:DOWN:0.1 --key 9:SHUTTER:0.2 --key 14:POWER:3 --key 21:SHUTTER:0.2 --seconds 24 \
    --shot 5.5:emu-out/hidden-not.png --shot 8.8:emu-out/hidden-shown.png --shot 23:emu-out/hidden-again.png > emu-out/hidden.log 2>&1 || true &
# Leaving a program restarts the camera with no camera.elf or launcher.elf on the card, and when the flash does not hold our application, which
# lists camera.elf too. (The emulator's flash holds the stock firmware: that is what comes up.)
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-bare.img APPS/demo.elf=../demo/build/demo.elf > /dev/null
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-flash.img APPS/camera.elf=build/camera.elf APPS/demo.elf=../demo/build/demo.elf > /dev/null
$EMU --sd emu-out/card-bare.img --restart --key 3:DOWN:0.1 --key 3.4:DOWN:0.1 --key 3.8:DOWN:0.1 --key 4.3:SHUTTER:0.2 --key 6:SHUTTER:0.2 \
    --key 10:POWER:4 --seconds 18 > emu-out/bare.log 2>&1 || true &
$EMU --sd emu-out/card-flash.img --from-flash --restart --key 3:DOWN:0.1 --key 3.4:DOWN:0.1 --key 3.8:DOWN:0.1 --key 4.3:SHUTTER:0.2 --key 5.5:DOWN:0.2 \
    --key 6:SHUTTER:0.2 --key 10:POWER:4 --seconds 18 --shot 5.2:emu-out/flash.png > emu-out/flash.log 2>&1 || true &
python3 $ROOT/tools/flash_image.py --starter ../flashboot/installed/flashboot.elf --no-stock build build/camera.elf emu-out/flash.bin > emu-out/flash-image.txt
cp emu-out/card-bare.img emu-out/card-again.img
$ROOT/emu/target/release/vpcemu --flash emu-out/flash.bin --sram-noise --guard-boot --restart --timer3 --te-ms 16.7 -v --sd emu-out/card-again.img \
    --key 5:DOWN:0.1 --key 5.4:DOWN:0.1 --key 5.8:DOWN:0.1 --key 6.3:SHUTTER:0.2 --key 8:SHUTTER:0.2 --key 12:POWER:2.5 --seconds 17 \
    --shot 13.9:emu-out/again-end.png --shot 14.9:emu-out/again-message.png --shot 16.5:emu-out/again.png > emu-out/again.log 2>&1 || true &
# a film with no picture (a recording cut off at its start) and a file that is no film; a recording stopped before its first picture
python3 ../apx/tools/check_resume.py make emu-out/whole.avi 2
# cut just after the start of the frames' list: a header and no picture
head -c "$(python3 -c "print(open('emu-out/whole.avi','rb').read().index(b'movi') + 4)")" emu-out/whole.avi > emu-out/empty.avi
printf 'this is no film\n' > emu-out/junk.avi
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-films.img VIDEO/MOV00001.AVI=emu-out/junk.avi VIDEO/MOV00002.AVI=emu-out/empty.avi > /dev/null
$EMU --sd emu-out/card-films.img --key 3:DOWN:0.1 --key 3.4:DOWN:0.1 --key 4:SHUTTER:0.2 --key 6:UP:0.2 --seconds 9 \
    --shot 5:emu-out/film-empty.png --shot 7:emu-out/film-junk.png > emu-out/films.log 2>&1 || true &
# APPS/autostart.elf starts with the application, once: left with POWER held, the menu comes. PRINT held: the menu. A damaged one: said.
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-auto.img APPS/camera.elf=build/camera.elf APPS/AutoStart.ELF=../demo/build/demo.elf > /dev/null
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-auto-broken.img APPS/autostart.elf=emu-out/broken.elf > /dev/null
$EMU --sd emu-out/card-auto.img --key 8:POWER:4 --seconds 20 --shot 7:emu-out/auto.png --shot 19:emu-out/auto-back.png > emu-out/auto.log 2>&1 || true &
$EMU --sd emu-out/card-auto.img --key 0:PRINT:5 --seconds 8 --shot 7:emu-out/auto-skip.png > emu-out/auto-skip.log 2>&1 || true &
$EMU --sd emu-out/card-auto.img --key 0.7:POWER:4 --seconds 7 > emu-out/auto-power.log 2>&1 || true &
$EMU --sd emu-out/card-auto-broken.img --key 7:BACK:0.2 --seconds 9 --shot 6:emu-out/auto-broken.png > emu-out/auto-broken.log 2>&1 || true &
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-short.img > /dev/null
$EMU --dvp-ms 1500 --sd emu-out/card-short.img --sd-out emu-out/card-short-after.img --key 3:DOWN:0.1 --key 3.5:SHUTTER:0.2 --key 6:SHUTTER:0.2 \
    --key 6.45:SHUTTER:0.1 --seconds 10 > emu-out/short.log 2>&1 || true &
# the alarm; the emulator's clock reads 24 December 2026, 12:00 at the start
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-clock.img > /dev/null
$EMU --sd emu-out/card-clock.img --key 3:DOWN:0.1 --key 3.3:DOWN:0.1 --key 3.6:DOWN:0.1 --key 3.9:DOWN:0.1 --key 4.3:SHUTTER:0.2 --key 5.5:SHUTTER:0.2 \
    --key 6.5:UP:0.2 --key 7.5:BACK:0.2 --seconds 10 --shot 5:emu-out/clock.png --shot 7:emu-out/clock-edit.png --shot 9:emu-out/clock-set.png > emu-out/clock.log 2>&1 || true &
printf 'alarm=12:01\nalarm-on=1\n' > emu-out/alarm.cfg
for s in ring stopalarm; do python3 $ROOT/emu/tools/mkfat32.py emu-out/card-$s.img CAMERA.CFG=emu-out/alarm.cfg > /dev/null; done
# (unused for a minute it would turn off: not while it rings)
printf 'alarm=12:01\nalarm-on=1\nsaver=1\noff=1\n' > emu-out/unanswered.cfg
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-unanswered.img CAMERA.CFG=emu-out/unanswered.cfg > /dev/null
printf 'alarm=13:00\nalarm-on=1\nsaver=1\noff=1\n' > emu-out/armedoff.cfg
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-armedoff.img CAMERA.CFG=emu-out/armedoff.cfg > /dev/null
$EMU --sd emu-out/card-armedoff.img --seconds 66 > emu-out/armedoff.log 2>&1 || true &
$EMU --sd emu-out/card-ring.img --key 63:DOWN:0.2 --seconds 68 --shot 62:emu-out/ringing.png --shot 66:emu-out/snoozed.png > emu-out/ring.log 2>&1 || true &
$EMU --paper-sensor present --sd emu-out/card-stopalarm.img --sd-out emu-out/card-stopalarm-after.img --key 63:SHUTTER:0.2 --seconds 92 \
    --shot 66:emu-out/ticket-printing.png --paper emu-out/ticket.png > emu-out/stopalarm.log 2>&1 || true &
$EMU --sd emu-out/card-unanswered.img --seconds 185 > emu-out/unanswered.log 2>&1 || true &
printf 'alarm=11:58\nalarm-on=1\n' > emu-out/woken.cfg
printf 'alarm=11:58\nalarm-on=1\nalarm-done=851428740\n' > emu-out/rebooted.cfg
for s in woken rebooted; do python3 $ROOT/emu/tools/mkfat32.py emu-out/card-$s.img CAMERA.CFG=emu-out/$s.cfg > /dev/null; done
$EMU --sd emu-out/card-woken.img --sd-out emu-out/card-woken-after.img --key 5:SHUTTER:0.2 --seconds 9 --shot 4:emu-out/woken.png > emu-out/woken.log 2>&1 || true &
$EMU --sd emu-out/card-rebooted.img --seconds 6 > emu-out/rebooted.log 2>&1 || true &
printf 'alarm=11:55\nalarm-on=1\n' > emu-out/late.cfg
for s in alarmwake stale; do python3 $ROOT/emu/tools/mkfat32.py emu-out/card-$s.img CAMERA.CFG=emu-out/late.cfg > /dev/null; done
# switched on from off by the clock's alarm: from a flash image, as jt5295's cold checks start it
python3 $ROOT/emu/tools/mkcoldboot.py build/camera.elf emu-out/camera.bin > /dev/null
$ROOT/emu/target/release/vpcemu --flash emu-out/camera.bin --guard-boot --sram-noise --spr 8840=ffedffff,8844=fffffff7,8848=ffffffff --timer3 --te-ms 16.7 \
    --sensors --dvp --scene emu-out/busy.pgm --adc1 812 -v --alarm-wake --sd emu-out/card-alarmwake.img --key 5:DOWN:0.2 --seconds 9 --shot 4:emu-out/alarm-wake.png \
    > emu-out/alarmwake.log 2>&1 < /dev/null || true &
$EMU --sd emu-out/card-stale.img --seconds 6 > emu-out/stale.log 2>&1 || true &
printf 'alarm=13:00\nalarm-on=1\n' > emu-out/warn.cfg
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-warn.img CAMERA.CFG=emu-out/warn.cfg APPS/demo.elf=../demo/build/demo.elf > /dev/null
$EMU --sd emu-out/card-warn.img --key 3:DOWN:0.1 --key 3.4:DOWN:0.1 --key 3.8:DOWN:0.1 --key 4.3:SHUTTER:0.2 --key 6:SHUTTER:0.2 --key 7.5:BACK:0.2 \
    --key 9:SHUTTER:0.2 --key 10.5:SHUTTER:0.2 --seconds 14 --shot 7:emu-out/warn.png --shot 8.5:emu-out/warn-back.png > emu-out/warn.log 2>&1 || true &
cp emu-out/card.img emu-out/card-hdr.img
$EMU --dvp-ms 83 --sd emu-out/card-hdr.img --sd-out emu-out/card-hdr-after.img --key 3:SHUTTER:0.2 --key 5:M:1 --key 6.8:SHUTTER:0.2 --key 7.2:SHUTTER:0.2 \
    --key 15:UP:1 --key 16.5:SHUTTER:0.2 --key 21:M:0.2 --key 24:SHUTTER:0.2 --key 29:M:1 --key 31:SHUTTER:0.2 --key 33:M:1 --key 34.5:BACK:0.2 --key 35:UP:0.1 --key 35.5:SHUTTER:0.2 \
    --key 36:DOWN:0.1 --key 36.4:DOWN:0.1 --key 36.8:DOWN:0.1 --key 37.2:DOWN:0.1 --seconds 38.5 \
    --shot 6.4:emu-out/hdr-on.png --shot 7.5:emu-out/hdr-still.png --shot 9:emu-out/hdr-wait.png --shot 30.6:emu-out/hdr-off.png --shot 38:emu-out/hdr-setting.png > emu-out/hdr.log 2>&1 || true &
printf 'print=1\nhdr=1\nstamp=1\n' > emu-out/hdr.cfg
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-hdr-print.img CAMERA.CFG=emu-out/hdr.cfg > /dev/null
$EMU --dvp-ms 83 --paper-sensor present --sd emu-out/card-hdr-print.img --key 3:SHUTTER:0.2 --key 5:SHUTTER:0.2 --key 31:SHUTTER:0.2 --seconds 36 \
    --shot 14:emu-out/hdr-printing.png > emu-out/hdr-print.log 2>&1 || true &
$EMU --sd emu-out/card-idle.img --seconds 66 > emu-out/idle.log 2>&1 || true &
$EMU --sd emu-out/card-idle.img --usb emu-out/usb --seconds 66 > emu-out/plugged.log 2>&1 || true &
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-standby.img > /dev/null
$EMU --sd emu-out/card-standby.img --usb emu-out/usb-standby --usb-reader --key 4:POWER:2.5 --key 10:POWER:0.4 --seconds 13 > emu-out/standby.log 2>&1 || true &
cp emu-out/card.img emu-out/card-keys.img
python3 tests/keys.py > emu-out/keys.txt 2>&1 || true &
wait

expect() {   # session, then what its log must say, in this order
    local session=$1 text at=0 found; shift
    for text in "$@"; do
        found=$(tail -n +$((at + 1)) emu-out/"$session".log | grep -n -m1 -- "$text" | cut -d: -f1) || true
        if [ -z "$found" ]; then echo "PROBLEM: $session: no \"$text\"$([ $at = 0 ] || echo " after line $at of its log")"; return; fi
        at=$((at + found))
    done
    ! grep "RUST PANIC" emu-out/"$session".log | sed 's/^/PROBLEM: /' | grep . || return 0
    echo "$session: as expected"
}
expect photo 'page photo' 'lens Front' 'PHO00001.JPG written' 'PHO00002.JPG written' 'zoom 1.1' 'PHO00003.JPG written' 'settings saved' \
    'PHO00004.JPG written' 'print Ok(Report { lines: 512, fed: 80,' 'lens Selfie' 'page menu'
expect hot 'printing on' 'PHO00001.JPG written' 'TooHot after Report { lines: [1-9]'
expect nocard 'card: NoCard' 'page settings' 'settings not saved' 'page photo' '1 photo(s) lost: NoCard' 'apx: power off' 'power-off sequence sent'

expect play 'PHO00002.JPG written' 'page play back' 'play back: 2 files' 'PHO00001.JPG deleted' 'print Ok(Report { lines: 512' 'page menu'
expect video 'page video' 'recording MOV00001.AVI' 'MOV00001.AVI: [0-9]* frames' 'page play back' 'play back: 1 files' 'playing /VIDEO/MOV00001.AVI' 'played to' 'MOV00001.AVI deleted' 'page menu'
expect apps 'page applications' '2 applications' 'broken.elf not started: Damaged' 'starting demo.elf' 'back to the launcher' 'camera: build' 'page applications' '2 applications' 'page menu' 'apx: power off'
expect home 'page applications' 'broken.elf not started: Damaged' 'starting demo.elf' 'back to the launcher' 'launcher: build'
expect hidden 'page applications' ' 1 applications' '1 hidden applications shown' 'starting demo.hidden' 'VPC-DEMO: MENU' 'back to the launcher' 'camera: build' 'page applications' ' 1 applications'
expect clock 'camera: page clock' 'camera: clock 2026-12-24 12:00' 'alarm: edit 07:00 on=0 days=0' 'alarm: next 2026-12-25 08:00, chip set: true'
expect ring 'alarm: next 2026-12-24 12:01, chip set: true' 'alarm: ringing at 12:01, [01] s late, chip pending true' 'alarm: snoozed to 12:10, chip set: true'
expect stopalarm 'alarm: ringing at 12:01' 'alarm: stopped, off' 'print Ok(Report'
expect unanswered 'alarm: ringing at 12:01' 'alarm: snoozed to 12:12, chip set: true'
! grep -q 'unused for' emu-out/unanswered.log || echo 'PROBLEM: unanswered: turned off while ringing'
expect armedoff 'alarm: next 2026-12-24 13:00, chip set: true' 'unused for 1 min' 'apx: power off'
expect bare '1 applications' 'starting demo.elf' 'watchdog control = 0x39' 'restarting from the flash' 'PSRM:'
expect flash '2 applications' 'starting demo.elf' 'watchdog control = 0x39' 'restarting from the flash' 'PSRM:'
expect again 'FLASHBOOT: program loaded' 'camera: build' '1 applications' 'starting demo.elf' 'VPC-DEMO: MENU' 'back to the launcher' 'camera: build'
! grep -q 'restarting from the flash' emu-out/again.log || echo 'PROBLEM: again: the return was a restart'
python3 - <<'P' || echo 'PROBLEM: again: no message on the screen'
from PIL import Image
box, end = (Image.open(f'emu-out/again-{n}.png').convert('L').crop((48, 104, 272, 136)) for n in ('message', 'end'))
# the box: its frame white, its ground dark, and not what the program or its gauge showed
assert min(box.crop((0, 0, 224, 1)).getdata()) > 200 and box.getpixel((3, 3)) < 40 and box.tobytes() != end.tobytes()
P
expect woken 'alarm: ringing at 12:00, from the start' 'alarm: stopped, off'
expect rebooted 'alarm: next 2026-12-25 11:58' 'camera: build'
! grep -q 'alarm: ringing' emu-out/rebooted.log || echo 'PROBLEM: rebooted: rings again'
expect alarmwake 'cold start: supplies were off, chip not set up, alarm pending' 'alarm: ringing at 12:00, from the start, 30[0-9] s late, chip pending true' 'alarm: snoozed to 12:09'
expect stale 'alarm: next 2026-12-25 11:55' 'camera: build'
! grep -q 'alarm: ringing' emu-out/stale.log || echo 'PROBLEM: stale: rings'
expect warn 'alarm due' 'alarm due' 'camera: starting demo.elf'
expect films 'play back: 2 files' 'MOV00002.AVI: Film vide' 'MOV00001.AVI: Film illisible'
expect apps 'camera: build' 'autostart: no APPS/autostart.elf' 'page applications'
expect auto 'camera: build' 'autostart: APPS/autostart.elf' 'starting AutoStart.ELF' 'VPC-DEMO: MENU' 'back to the launcher' 'camera: build' 'autostart: not after a program'
[ "$(grep -c 'starting AutoStart.ELF' emu-out/auto.log)" = 1 ] || echo 'PROBLEM: auto: the program was not started exactly once'
expect auto-skip 'camera: build' 'autostart: skipped, PRINT is held'
! grep -q 'camera: starting AutoStart' emu-out/auto-skip.log || echo 'PROBLEM: auto-skip: started with PRINT held'
expect auto-power 'autostart: PRINT calls it off' 'autostart: APPS/autostart.elf' 'VPC-DEMO: MENU'
! grep -q 'back to the launcher' emu-out/auto-power.log || echo 'PROBLEM: auto-power: the press before the program ended it'
expect auto-broken 'autostart: APPS/autostart.elf' 'autostart.elf not started: Damaged' 'page menu'
expect short 'recording MOV00001.AVI' 'MOV00001.AVI has no picture: removed'
! python3 $ROOT/emu/tools/mkfat32.py --list emu-out/card-short-after.img | grep -q 'MOV0' || echo 'PROBLEM: short: the empty film is still on the card'
expect format 'page settings' 'card formatted' 'settings saved' 'play back: 0 files'
expect usb 'apx: live disk: on' 'page computer' 'page usb disk' 'apx: live disk: off' 'disk ready' 'wrote 8 blocks and read them back: same' 'apx: usb disk: over, .* 0 errors' 'apx: live disk: on' 'page menu'
expect webcam 'page computer' 'page webcam' 'apx: live disk: off' 'camera: webcam' 'vendor request INFO: status 0: .*"link":"' 'frame 640x480 of' 'lens Selfie' 'webcam over' 'apx: live disk: on' 'page menu'
expect resume 'playing /VIDEO/MOV00001.AVI' 'played to'
python3 ../apx/tools/check_resume.py check emu-out/resume.wav > emu-out/resume.txt || true
grep -q '^problems: none' emu-out/resume.txt || { echo 'PROBLEM: resume:'; cat emu-out/resume.txt; }
for film in seek cut; do
    expect $film 'playing /VIDEO/MOV00001.AVI: ' 'film at [1-9][0-9]* ms' 'film at [1-9][0-9]* ms' 'film at 0 ms' 'film at [0-9]* ms, paused' 'played to'
    python3 ../apx/tools/check_resume.py check emu-out/$film.wav emu-out/$film.log > emu-out/$film.txt || true
    grep -q '^problems: none' emu-out/$film.txt || { echo "PROBLEM: $film:"; cat emu-out/$film.txt; }
    paused=$(sed -n 's/.*film at \([0-9]*\) ms, paused.*/\1/p' emu-out/$film.log | head -1)
    python3 ../apx/tools/check_resume.py picture emu-out/$film-paused.png $((${paused:-0} / 100)) > emu-out/$film-picture.txt || true
    grep -q '^problems: none' emu-out/$film-picture.txt || { echo "PROBLEM: $film:"; cat emu-out/$film-picture.txt; }
done
expect thm 'PHO00001.JPG written' 'longest wait between two pictures' 'played to' 'print Ok(Report .*refusals: [1-9][0-9]*, refusal: Some(Value(1023))' 'Thermistor after Report { lines: [1-9]' 'message: .*(THM)'
grep -a -q 'print Err(Thermistor)' emu-out/card-thm-after.img || echo 'PROBLEM: thm: no log on the card'
expect hold 'zoom 4.0' 'zoom 3.9' 'clock set to DateTime { year: 2034, month: 11, day: 24,'
expect stop 'PHO00001.JPG written' 'print Err(Stopped)' 'message: '
expect hdr 'camera: hdr on' 'settings saved' 'hdr: shots in .* merged in' 'PHO00001.JPG written' 'hdr: shots in' 'PHO00002.JPG written' 'zoom' 'hdr: shots in' 'PHO00003.JPG written' \
    'lens Selfie' 'hdr: shots in' 'PHO00004.JPG written' 'camera: hdr off' 'PHO00005.JPG written' 'camera: hdr on' 'page settings'
[ "$(grep -c 'hdr: shots in' emu-out/hdr.log)" = 4 ] || echo 'PROBLEM: hdr: not four HDR photos'
[ "$(grep -c 'lens Selfie' emu-out/hdr.log)" = 1 ] || echo 'PROBLEM: hdr: the lens changed when M was held'
expect hdr-print 'hdr: shots in' 'PHO00001.JPG written' 'print Ok(Report { lines: 512' 'hdr: shots in' 'PHO00002.JPG written'
expect idle 'unused for 1 min' 'apx: power off'
expect plugged 'screen off'
expect standby 'apx: power off' 'apx: off, the computer keeps the camera' 'apx: POWER: restarting' 'watchdog reset requested'
! grep -q 'unused for' emu-out/plugged.log || echo 'PROBLEM: plugged: powered off with a computer connected'

# the printed photo: what the head got is the page in memory
python3 ../apx/tools/check_head.py emu-out/photo.head --buffer emu-out/page.raw --lines 512 --expect-lines 512 --cap 201 --base 177 > emu-out/photo.head.txt || true
grep -q '^keys: as expected' emu-out/keys.txt || { echo 'PROBLEM: keys:'; cat emu-out/keys.txt; }
grep "^problems" emu-out/photo.head.txt || echo "PROBLEM: no head check"

# the card as a disk all the time
./run_live_checks.sh
