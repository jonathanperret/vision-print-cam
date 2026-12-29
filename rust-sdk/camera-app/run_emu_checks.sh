#!/bin/bash
# The camera application in the emulator, in some thirty-six sessions at once. Host only: no USB, no camera. (The card as a disk all the time: run_live_checks.sh.)
#   (cd ../../emu && cargo build --release -p vpcemu) && ./run_emu_checks.sh        (SHARE=1/4: a quarter of them, tools/share.sh)
#   photo   from pins the stock firmware has not set up: photos saved (the keys answer meanwhile, shots in a row), printing switched on, one saved and printed, the torch, the other lens
#           (all the prints here are stopped with BACK after a few millimetres: one to its end, and the head too hot, are ../devices')
#   plugged saver and power-off both at one minute, left alone with a computer on USB: dark, but on (off without one: armedoff)
#   usb     the card as a disk of the emulator's computer: read, written, ejected; back to the menu
#   hold    UP and DOWN held: the zoom to its end and one step back, the zoom's marks; a date set with held keys
#   play    two photos, then Play back: the older one deleted after asking, the other printed
#   video   a film recorded with sound, zoomed, the torch lit meanwhile, then played back and deleted
#   format  a card with a file on it formatted from the settings: asked first, the settings saved again
#   webcam  the emulator's computer opens the camera, which is on the menu: pictures and sound, zoomed, the other lens, its disk read meanwhile; back to the menu
#   both    the same on the USB disk page, blocks written meanwhile; BACK without an eject: the camera leaves the bus and is back with its own card
#   resume  a film paused and resumed: the speaker gets the film's samples and no others
#   seek, cut  a film gone through with UP and DOWN, with and without an index: sound and picture at the places said
#   auto, auto-skip, auto-broken  APPS/autostart.elf (in other letters) started in place of the menu, and not again when it is left; not
#           with PRINT held; a damaged one refused on the Applications page
#   auto-power  POWER held from the second given to PRINT on: the program starts all the same, and that press does not end it
#   thm     a photo, a film recorded and played, the photo printed: one bad reading of the head's temperature is read again; printed
#           once more with the reading staying bad: stopped, said so, and the log on the card
#   home    Applications: a damaged program refused, the demo started and left: back to the camera application
#   hidden  a program named .hidden: shown by its keys only, started, left; a file that is none stays out
#   bare, flash  a card with only the demo: a restart when it is left; started as from the flash: camera.elf listed, the same restart
#   again   the application in a flash image, started by the starter (POWER held): back from a program without a restart, the face on the screen meanwhile
#   films, short  a film with no picture and a file that is none; a recording that ends before its first picture
#   clock  the Horloge page: the alarm set for the next morning
#   midnight  the New Year theme from the settings file: the countdown, a framed photo, the fireworks
#   festive   the theme and HDR, what needs the most memory: two photos, then a film
#   warn  a program chosen an hour before the alarm: asked first; BACK stays, SHUTTER twice starts it
#   armedoff  unused for a minute with an alarm set: off all the same
#   woken, rebooted  started just after the alarm's time: rings; after it was stopped: does not
#   alarmwake, stale  five minutes after: rings if the chip's alarm switched the camera on (no key, from a flash image), else not
#   ring, stopalarm  an alarm a minute ahead: snoozed with a key; stopped, its ticket printed
#   unanswered  an alarm just past at the start, left alone for its two minutes: snoozes by itself, and the camera stays on
#   hdr     M held on the Photo page: HDR on; two HDR photos in a row, one zoomed, M pressed still the other lens, HDR off again, a photo;
#           the setting's row. hdr-print: one from the settings file, printed
#   keys    Settings, Calibrate keys, all of it, then three keys at once (tests/keys.py; other cameras: ../ladder-test)
#   nocard  no card: the menu, the settings, the language; a photo refused; a message; POWER let go too early, then once the eye is half shut: off, with its sound
# The sensors, the paper and the card are the emulator's invented models. Output in emu-out/, screen pictures included.
set -eu
cd "$(dirname "$0")"
rm -rf emu-out; mkdir -p emu-out
ROOT=../..
. $ROOT/tools/share.sh
run() { session "$1" "emu-out/$1.log" "${@:2}"; }      # NAME COMMAND...
rustc --edition 2024 --test -O src/order.rs -o emu-out/order-test 2> emu-out/order.txt && emu-out/order-test >> emu-out/order.txt 2>&1 || { echo 'PROBLEM: src/order.rs'; tail -8 emu-out/order.txt; }
PAGE=$($ROOT/tools/vpc/target/release/vpc symbol camera printer4PAGE)
python3 ../pd1000/tools/gen_scene.py busy emu-out/busy.pgm
python3 $ROOT/emu/tools/mkfat32.py emu-out/card.img > /dev/null
printf 'saver=1\noff=1\n' > emu-out/idle.cfg
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-idle.img CAMERA.CFG=emu-out/idle.cfg > /dev/null
EMU="$ROOT/emu/target/release/vpcemu build/camera.elf --timer3 --te-ms 16.7 --sensors --dvp --scene emu-out/busy.pgm --adc1 812 -v"
QUICK="$EMU --skip 1.2:2.9"       # the menu is there at 0.7 s, the first key at 3

VPCEMU_HEAD=emu-out/photo.head run photo $QUICK --paper-sensor present --sd emu-out/card.img --sd-out emu-out/card-after.img \
    --key 3:SHUTTER:0.2 --key 4:SHUTTER:0.2 --key 4.6:SHUTTER:0.2 --key 5:UP:0.2 --key 7.5:SHUTTER:0.2 --key 9:PRINT:0.2 --key 12:SHUTTER:0.2 --key 14.5:BACK:0.3 --key 17.2:POWER:0.2 --key 18:M:0.2 --key 21:BACK:0.2 --seconds 22 \
    --shot 2.5:emu-out/menu.png --shot 5.5:emu-out/photo.png --shot 4.9:emu-out/saving.png --shot 8.2:emu-out/held.png --shot 14:emu-out/printing.png \
    --shot 20.5:emu-out/selfie.png --dump "$PAGE:30000:emu-out/page.raw" --paper emu-out/paper.png
run nocard $QUICK --wav emu-out/nocard.wav --key 3:DOWN:0.1 --key 3.2:DOWN:0.1 --key 3.4:DOWN:0.1 --key 3.6:DOWN:0.1 --key 3.8:DOWN:0.1 --key 4:SHUTTER:0.2 --key 5:DOWN:0.2 --key 6:SHUTTER:0.2 --key 7:DOWN:0.2 --key 8:SHUTTER:0.2 --key 9:BACK:0.2 \
    --key 9.4:UP:0.1 --key 9.8:UP:0.1 --key 10.2:UP:0.1 --key 10.6:UP:0.1 --key 10.8:UP:0.1 --key 11:SHUTTER:0.2 --key 14:SHUTTER:0.2 --key 16:POWER:0.65 --key 18:POWER:0.85 --seconds 22 \
    --shot 4.6:emu-out/settings.png --shot 6.6:emu-out/popup.png --shot 8.6:emu-out/settings-en.png --shot 15.5:emu-out/nocard.png
cp emu-out/card.img emu-out/card-hold.img
run hold $QUICK --sd emu-out/card-hold.img --key 3:SHUTTER:0.2 --key 5:UP:1.6 --key 8:UP:4 --key 13:DOWN:0.2 --key 15:BACK:0.2 \
    --key 15.3:DOWN:0.1 --key 15.7:DOWN:0.1 --key 16.1:DOWN:0.1 --key 16.5:DOWN:0.1 --key 16.75:DOWN:0.1 --key 17:SHUTTER:0.2 --key 17.6:UP:0.1 --key 18:UP:0.1 --key 18.5:UP:0.1 --key 19:UP:0.2 --key 20:SHUTTER:0.2 --key 21:UP:1.5 --key 23:SHUTTER:0.2 \
    --key 23.4:DOWN:0.2 --key 23.85:SHUTTER:0.2 --key 24.3:SHUTTER:0.2 --key 24.75:SHUTTER:0.2 --key 25.2:SHUTTER:0.2 --key 25.65:SHUTTER:0.2 --seconds 26.5 \
    --shot 5.7:emu-out/zoom-start.png --shot 6.3:emu-out/zooming.png --shot 11.9:emu-out/zoomed.png --shot 13.95:emu-out/zoom-fading.png --shot 14.6:emu-out/zoom-after.png --shot 22.8:emu-out/date.png
cp emu-out/card.img emu-out/card-usb.img
run usb $QUICK --sd emu-out/card-usb.img --usb emu-out/usb-disk --usb-reader --key 3:DOWN:0.1 --key 3.4:DOWN:0.1 --key 3.8:DOWN:0.1 --key 4.2:DOWN:0.1 --key 4.6:DOWN:0.1 --key 5:DOWN:0.1 --key 5.3:SHUTTER:0.2 --key 5.7:SHUTTER:0.2 --seconds 15 \
    --shot 3.5:emu-out/menu-usb.png --shot 5.6:emu-out/computer.png --shot 6.4:emu-out/usb.png --shot 13.5:emu-out/usb-over.png
cp emu-out/card.img emu-out/card-play.img
run play $QUICK --paper-sensor present --sd emu-out/card-play.img --key 3:SHUTTER:0.2 --key 5:SHUTTER:0.2 --key 6:SHUTTER:0.2 --key 7.5:BACK:0.2 \
    --key 8.1:DOWN:0.1 --key 8.5:DOWN:0.1 --key 9:SHUTTER:0.2 --key 11:DOWN:0.2 --key 12:M:0.2 --key 13:UP:0.2 --key 14:SHUTTER:0.2 --key 15.3:SHUTTER:0.2 --key 16:PRINT:0.2 \
    --key 18.5:BACK:0.3 --key 22:BACK:0.2 --seconds 22.5 --shot 10.5:emu-out/play.png --shot 12.7:emu-out/delete.png --shot 15.5:emu-out/deleted.png --shot 18:emu-out/play-printing.png
cp emu-out/card.img emu-out/card-video.img
run video $QUICK --dvp-ms 83 --sd emu-out/card-video.img --sd-out emu-out/card-video-after.img --key 3:DOWN:0.1 --key 3.5:SHUTTER:0.2 --key 6:UP:0.2 \
    --key 9:SHUTTER:0.2 --key 10:POWER:0.2 --key 11:UP:1.2 --key 13:SHUTTER:0.2 --key 13.7:BACK:0.2 --key 14.3:DOWN:0.2 --key 14.9:SHUTTER:0.2 --key 16.7:SHUTTER:0.2 \
    --key 21.3:M:0.2 --key 22:UP:0.2 --key 22.7:SHUTTER:0.2 --key 23.4:BACK:0.2 --seconds 24.6 --shot 5.5:emu-out/video.png --shot 6.5:emu-out/film-zoom.png \
    --shot 11.5:emu-out/recording.png --shot 16.2:emu-out/play-film.png --shot 18.2:emu-out/playing.png --shot 24.2:emu-out/menu4.png
cp emu-out/card.img emu-out/card-webcam.img
# (the emulator's computer opens the video by itself, takes three pictures of a size at a time, and closes it)
run webcam $QUICK --sd emu-out/card-webcam.img --usb emu-out/webcam --usb-reader --usb-reader-blocks 2048 --usb-video 5 --key 5.6:UP:0.1 --key 5.9:M:0.1 \
    --seconds 12 --shot 5.7:emu-out/webcam.png --shot 11.5:emu-out/webcam-over.png
cp emu-out/card.img emu-out/card-both.img
run both $QUICK --sd emu-out/card-both.img --usb emu-out/both --usb-reader --usb-reader-blocks 2048 --usb-keep --usb-video 11.5 --key 3:DOWN:0.1 --key 3.4:DOWN:0.1 --key 3.8:DOWN:0.1 --key 4.2:DOWN:0.1 --key 4.6:DOWN:0.1 --key 5:DOWN:0.1 --key 5.3:SHUTTER:0.2 --key 5.7:SHUTTER:0.2 \
    --key 11.75:BACK:0.2 --seconds 19 --shot 11.7:emu-out/both.png
cp emu-out/card.img emu-out/card-thm.img
# (five bad readings of 16 ms: a line takes about 30 ms, and one window alone is met or missed by chance)
run thm $QUICK --dvp-ms 83 --paper-sensor present --sd emu-out/card-thm.img --sd-out emu-out/card-thm-after.img --key 3:SHUTTER:0.2 --key 5:SHUTTER:0.2 \
    --key 6.5:BACK:0.2 --key 7:DOWN:0.1 --key 7.5:SHUTTER:0.2 --key 9:SHUTTER:0.2 --key 12:SHUTTER:0.2 --key 12.6:BACK:0.2 --key 13.4:DOWN:0.1 --key 14:SHUTTER:0.2 \
    --key 15:SHUTTER:0.2 --key 18.6:DOWN:0.2 --key 19.4:PRINT:0.2 --adc1-at 21.4:1023 --adc1-at 21.416:812 --adc1-at 21.721:1023 --adc1-at 21.737:812 --adc1-at 22.01:1023 --adc1-at 22.026:812 --adc1-at 22.307:1023 --adc1-at 22.323:812 --adc1-at 22.619:1023 --adc1-at 22.635:812 --key 23.2:BACK:0.3 --key 25.2:PRINT:0.2 --adc1-at 27.7:1023 --seconds 31 \
    --shot 30.2:emu-out/thm.png
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-format.img PHOTO/PHO00007.JPG=@old > /dev/null
run format $QUICK --sd emu-out/card-format.img --sd-out emu-out/card-format-after.img --key 3:DOWN:0.1 --key 3.3:DOWN:0.1 --key 3.6:DOWN:0.1 --key 3.9:DOWN:0.1 --key 4.1:DOWN:0.1 --key 4.3:SHUTTER:0.2 \
    --key 5:UP:0.1 --key 5.5:UP:0.1 --key 6:SHUTTER:0.2 --key 7:UP:0.1 --key 8:SHUTTER:0.2 --key 10:BACK:0.2 --key 10.4:UP:0.1 --key 10.6:UP:0.1 --key 10.8:UP:0.1 --key 11.2:SHUTTER:0.2 --seconds 14 \
    --shot 7.5:emu-out/format-ask.png --shot 9.5:emu-out/formatted.png
python3 ../apx/tools/check_resume.py make emu-out/resume.avi
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-resume.img VIDEO/MOV00001.AVI=emu-out/resume.avi > /dev/null
run resume $QUICK --sd emu-out/card-resume.img --wav emu-out/resume.wav --key 3:DOWN:0.1 --key 3.4:DOWN:0.1 --key 3.9:SHUTTER:0.2 --key 5:SHUTTER:0.2 \
    --key 6:SHUTTER:0.1 --key 6.4:SHUTTER:0.1 --key 7.1:SHUTTER:0.1 --key 7.5:SHUTTER:0.1 --key 7.93:SHUTTER:0.1 --key 8.4:SHUTTER:0.1 \
    --key 8.77:SHUTTER:0.1 --key 9.2:SHUTTER:0.1 --seconds 13
# a film of 30 s, with an index and as a recording cut off (no index, no length): jumps, keys held to both ends, while paused
for film in seek cut; do
    python3 ../apx/tools/check_resume.py make emu-out/$film.avi 30 $([ $film = seek ] || echo cut)
    python3 $ROOT/emu/tools/mkfat32.py emu-out/card-$film.img VIDEO/MOV00001.AVI=emu-out/$film.avi > /dev/null
    run $film $QUICK --sd emu-out/card-$film.img --wav emu-out/$film.wav --key 3:DOWN:0.1 --key 3.4:DOWN:0.1 --key 3.9:SHUTTER:0.2 --key 5:SHUTTER:0.2 \
        --key 7:UP:0.2 --key 9:UP:1.5 --key 12:DOWN:5 --key 19:SHUTTER:0.2 --key 20:UP:0.2 --key 23:SHUTTER:0.2 --key 25:UP:5 --seconds 30.8 \
        --shot 22:emu-out/$film-paused.png --shot 6.5:emu-out/$film-playing.png
done
# Applications: a damaged program refused, one started, left with POWER held: the camera comes back.
head -c 100000 ../demo/build/demo.elf > emu-out/broken.elf
APPS="APPS/demo.elf=../demo/build/demo.elf APPS/broken.elf=emu-out/broken.elf APPS/camera.elf=build/camera.elf"
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-home.img $APPS > /dev/null
run home $QUICK --sd emu-out/card-home.img --key 3:DOWN:0.1 --key 3.4:DOWN:0.1 --key 3.8:DOWN:0.1 --key 4.3:SHUTTER:0.2 --key 6:SHUTTER:0.2 --key 8:DOWN:0.2 \
    --key 9.5:SHUTTER:0.2 --key 12:POWER:4 --key 17.5:SHUTTER:0.2 --key 19.5:BACK:0.2 --key 20.3:POWER:3.8 --seconds 26 \
    --shot 5.5:emu-out/home.png --shot 7:emu-out/home-broken.png --shot 17.2:emu-out/home-back.png
printf 'no program\n' > emu-out/none.hidden
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-hidden.img APPS/camera.elf=build/camera.elf APPS/hello.elf=../example/build/hello.elf APPS/demo.hidden=../demo/build/demo.elf \
    APPS/none.hidden=emu-out/none.hidden > /dev/null
run hidden $QUICK --sd emu-out/card-hidden.img --key 3:DOWN:0.1 --key 3.4:DOWN:0.1 --key 3.8:DOWN:0.1 --key 4.3:SHUTTER:0.2 --key 6:UP:0.1 --key 6.3:UP:0.1 --key 6.6:DOWN:0.1 --key 6.9:DOWN:0.1 \
    --key 7.2:UP:0.1 --key 7.5:DOWN:0.1 --key 7.8:UP:0.1 --key 8.1:DOWN:0.1 --key 9:SHUTTER:0.2 --key 14:POWER:3 --key 21:SHUTTER:0.2 --seconds 24 \
    --shot 5.5:emu-out/hidden-not.png --shot 8.8:emu-out/hidden-shown.png --shot 23:emu-out/hidden-again.png
# Leaving a program restarts the camera with no camera.elf on the card, and when the flash does not hold our application, which
# lists camera.elf too. (The emulator's flash holds the stock firmware: that is what comes up.)
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-bare.img APPS/demo.elf=../demo/build/demo.elf > /dev/null
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-flash.img APPS/camera.elf=build/camera.elf APPS/demo.elf=../demo/build/demo.elf > /dev/null
run bare $QUICK --sd emu-out/card-bare.img --restart --key 3:DOWN:0.1 --key 3.4:DOWN:0.1 --key 3.8:DOWN:0.1 --key 4.3:SHUTTER:0.2 --key 6:SHUTTER:0.2 \
    --key 10:POWER:4 --seconds 18
run flash $QUICK --sd emu-out/card-flash.img --from-flash --restart --key 3:DOWN:0.1 --key 3.4:DOWN:0.1 --key 3.8:DOWN:0.1 --key 4.3:SHUTTER:0.2 --key 5.5:DOWN:0.2 \
    --key 6:SHUTTER:0.2 --key 10:POWER:4 --seconds 18 --shot 5.2:emu-out/flash.png
python3 $ROOT/tools/flash_image.py build build/camera.elf emu-out/flash.bin > emu-out/flash-image.txt
cp emu-out/card-bare.img emu-out/card-again.img
run again $ROOT/emu/target/release/vpcemu --flash emu-out/flash.bin --sram-noise --guard-boot --restart --timer3 --te-ms 16.7 -v --sd emu-out/card-again.img \
    --key 0:POWER:1.8 --key 5:DOWN:0.1 --key 5.4:DOWN:0.1 --key 5.8:DOWN:0.1 --key 6.3:SHUTTER:0.2 --key 8:SHUTTER:0.2 --key 12:POWER:2.5 --seconds 17 \
    --shot 13.4:emu-out/again-end.png --shot 14.2:emu-out/again-face.png --shot 16.5:emu-out/again.png
# a film with no picture (a recording cut off at its start) and a file that is no film; a recording stopped before its first picture
python3 ../apx/tools/check_resume.py make emu-out/whole.avi 2
# cut just after the start of the frames' list: a header and no picture
head -c "$(python3 -c "print(open('emu-out/whole.avi','rb').read().index(b'movi') + 4)")" emu-out/whole.avi > emu-out/empty.avi
printf 'this is no film\n' > emu-out/junk.avi
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-films.img VIDEO/MOV00001.AVI=emu-out/junk.avi VIDEO/MOV00002.AVI=emu-out/empty.avi > /dev/null
run films $QUICK --sd emu-out/card-films.img --key 3:DOWN:0.1 --key 3.4:DOWN:0.1 --key 4:SHUTTER:0.2 --key 6:UP:0.2 --seconds 7.2 \
    --shot 5:emu-out/film-empty.png --shot 7:emu-out/film-junk.png
# APPS/autostart.elf starts with the application, once: left with POWER held, the menu comes. PRINT held: the menu. A damaged one: said.
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-auto.img APPS/camera.elf=build/camera.elf APPS/AutoStart.ELF=../demo/build/demo.elf > /dev/null
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-auto-broken.img APPS/autostart.elf=emu-out/broken.elf > /dev/null
run auto $EMU --sd emu-out/card-auto.img --key 5:POWER:4 --seconds 12.5 --shot 4.8:emu-out/auto.png --shot 12:emu-out/auto-back.png
run auto-skip $EMU --sd emu-out/card-auto.img --key 0:PRINT:2 --seconds 3 --shot 2.8:emu-out/auto-skip.png
run auto-power $EMU --sd emu-out/card-auto.img --key 0.7:POWER:4 --seconds 7
run auto-broken $EMU --sd emu-out/card-auto-broken.img --key 7:BACK:0.2 --seconds 9 --shot 6:emu-out/auto-broken.png
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-short.img > /dev/null
run short $QUICK --dvp-ms 1500 --sd emu-out/card-short.img --sd-out emu-out/card-short-after.img --key 3:DOWN:0.1 --key 3.5:SHUTTER:0.2 --key 6:SHUTTER:0.2 \
    --key 6.45:SHUTTER:0.1 --seconds 10
# the alarm; the emulator's clock reads 24 December 2026, 12:00 at the start
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-clock.img > /dev/null
run clock $QUICK --sd emu-out/card-clock.img --key 3:DOWN:0.1 --key 3.3:DOWN:0.1 --key 3.6:DOWN:0.1 --key 3.9:DOWN:0.1 --key 4.3:SHUTTER:0.2 --key 5.5:SHUTTER:0.2 \
    --key 6.5:UP:0.2 --key 7.5:BACK:0.2 --seconds 10 --shot 5:emu-out/clock.png --shot 7:emu-out/clock-edit.png --shot 9:emu-out/clock-set.png
printf 'alarm=12:01\nalarm-on=1\n' > emu-out/alarm.cfg
for s in ring stopalarm; do python3 $ROOT/emu/tools/mkfat32.py emu-out/card-$s.img CAMERA.CFG=emu-out/alarm.cfg > /dev/null; done
# (unused for a minute it would turn off: not while it rings)
printf 'alarm=11:59\nalarm-on=1\nsaver=1\noff=1\n' > emu-out/unanswered.cfg
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-unanswered.img CAMERA.CFG=emu-out/unanswered.cfg > /dev/null
printf 'alarm=13:00\nalarm-on=1\nsaver=1\noff=1\n' > emu-out/armedoff.cfg
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-armedoff.img CAMERA.CFG=emu-out/armedoff.cfg > /dev/null
run armedoff $EMU --skip 1.2:59 --sd emu-out/card-armedoff.img --seconds 66
run ring $EMU --skip 1.2:59 --sd emu-out/card-ring.img --key 63:DOWN:0.2 --seconds 65 --shot 62:emu-out/ringing.png --shot 64.8:emu-out/snoozed.png
run stopalarm $EMU --skip 1.2:59 --paper-sensor present --sd emu-out/card-stopalarm.img --sd-out emu-out/card-stopalarm-after.img --key 63:SHUTTER:0.2 --seconds 67.5 \
    --shot 66:emu-out/ticket-printing.png --paper emu-out/ticket.png
run unanswered $EMU --skip 1.2:119 --sd emu-out/card-unanswered.img --seconds 122.5
printf 'alarm=11:58\nalarm-on=1\n' > emu-out/woken.cfg
printf 'alarm=11:58\nalarm-on=1\nalarm-done=851428740\n' > emu-out/rebooted.cfg
for s in woken rebooted; do python3 $ROOT/emu/tools/mkfat32.py emu-out/card-$s.img CAMERA.CFG=emu-out/$s.cfg > /dev/null; done
run woken $QUICK --sd emu-out/card-woken.img --sd-out emu-out/card-woken-after.img --key 5:SHUTTER:0.2 --seconds 7 --shot 4:emu-out/woken.png
run rebooted $QUICK --sd emu-out/card-rebooted.img --seconds 3
printf 'alarm=11:55\nalarm-on=1\n' > emu-out/late.cfg
for s in alarmwake stale; do python3 $ROOT/emu/tools/mkfat32.py emu-out/card-$s.img CAMERA.CFG=emu-out/late.cfg > /dev/null; done
# switched on from off by the clock's alarm: from a flash image, as jt5295's cold checks start it
python3 $ROOT/emu/tools/mkcoldboot.py build/camera.elf emu-out/camera.bin > /dev/null
run alarmwake $ROOT/emu/target/release/vpcemu --flash emu-out/camera.bin --guard-boot --sram-noise --spr 8840=ffedffff,8844=fffffff7,8848=ffffffff --timer3 --te-ms 16.7 \
    --sensors --dvp --scene emu-out/busy.pgm --adc1 812 -v --alarm-wake --sd emu-out/card-alarmwake.img --key 5:DOWN:0.2 --seconds 6 --shot 4:emu-out/alarm-wake.png
run stale $QUICK --sd emu-out/card-stale.img --seconds 3
printf 'theme=1\n' > emu-out/midnight.cfg
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-midnight.img CAMERA.CFG=emu-out/midnight.cfg > /dev/null
run midnight $QUICK --clock 2026-12-31T23:59:52 --sd emu-out/card-midnight.img --key 3:SHUTTER:0.2 --key 5:SHUTTER:0.2 --seconds 10 --shot 2.9:emu-out/new-year-menu.png --shot 6:emu-out/countdown.png --shot 9.5:emu-out/fireworks.png
printf 'theme=1\nhdr=1\n' > emu-out/festive.cfg
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-festive.img CAMERA.CFG=emu-out/festive.cfg > /dev/null
run festive $QUICK --sd emu-out/card-festive.img --key 3:SHUTTER:0.2 --key 5:SHUTTER:0.2 --key 9:SHUTTER:0.2 --key 13:BACK:0.2 --key 13.7:DOWN:0.1 --key 14.3:SHUTTER:0.2 --key 16.5:SHUTTER:0.2 \
    --key 18.5:SHUTTER:0.2 --seconds 20
printf 'alarm=13:00\nalarm-on=1\n' > emu-out/warn.cfg
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-warn.img CAMERA.CFG=emu-out/warn.cfg APPS/demo.elf=../demo/build/demo.elf > /dev/null
run warn $QUICK --sd emu-out/card-warn.img --key 3:DOWN:0.1 --key 3.4:DOWN:0.1 --key 3.8:DOWN:0.1 --key 4.3:SHUTTER:0.2 --key 6:SHUTTER:0.2 --key 7.5:BACK:0.2 \
    --key 9:SHUTTER:0.2 --key 10.5:SHUTTER:0.2 --seconds 14 --shot 7:emu-out/warn.png --shot 8.5:emu-out/warn-back.png
cp emu-out/card.img emu-out/card-hdr.img
run hdr $QUICK --dvp-ms 83 --sd emu-out/card-hdr.img --sd-out emu-out/card-hdr-after.img --key 3:SHUTTER:0.2 --key 5:M:1 --key 6.8:SHUTTER:0.2 --key 7.2:SHUTTER:0.2 \
    --key 13.9:UP:1 --key 15.1:SHUTTER:0.2 --key 18.9:M:0.2 --key 20.4:SHUTTER:0.2 --key 24.1:M:1 --key 25.9:SHUTTER:0.2 --key 26.6:M:1 --key 28.1:BACK:0.2 --key 28.6:UP:0.1 --key 29.1:SHUTTER:0.2 \
    --key 29.6:DOWN:0.1 --key 30:DOWN:0.1 --key 30.4:DOWN:0.1 --key 30.8:DOWN:0.1 --seconds 32.4 \
    --shot 6.4:emu-out/hdr-on.png --shot 7.5:emu-out/hdr-still.png --shot 9:emu-out/hdr-wait.png --shot 25.7:emu-out/hdr-off.png --shot 31.6:emu-out/hdr-setting.png
printf 'print=1\nhdr=1\nstamp=1\n' > emu-out/hdr.cfg
python3 $ROOT/emu/tools/mkfat32.py emu-out/card-hdr-print.img CAMERA.CFG=emu-out/hdr.cfg > /dev/null
run hdr-print $QUICK --dvp-ms 83 --paper-sensor present --sd emu-out/card-hdr-print.img --key 3:SHUTTER:0.2 --key 5:SHUTTER:0.2 --key 11:BACK:0.3 --key 15:SHUTTER:0.2 --seconds 20 \
    --shot 10:emu-out/hdr-printing.png
run plugged $EMU --skip 1.2:59 --sd emu-out/card-idle.img --usb emu-out/usb --seconds 63
cp emu-out/card.img emu-out/card-keys.img
if mine keys 30; then python3 tests/keys.py > emu-out/keys.txt 2>&1 || true & fi
wait

expect() {   # session, then what its log must say, in this order
    local session=$1 text at=0 found; shift
    ours "$session" || return 0
    for text in "$@"; do
        found=$(tail -n +$((at + 1)) emu-out/"$session".log | grep -n -m1 -- "$text" | cut -d: -f1) || true
        if [ -z "$found" ]; then echo "PROBLEM: $session: no \"$text\"$([ $at = 0 ] || echo " after line $at of its log")"; return; fi
        at=$((at + found))
    done
    ! grep "RUST PANIC" emu-out/"$session".log | sed 's/^/PROBLEM: /' | grep . || return 0
    echo "$session: as expected"
}
expect photo 'page photo' 'lens Front' 'PHO00001.JPG written' 'PHO00002.JPG written' 'zoom 1.1' 'PHO00003.JPG written' 'settings saved' \
    'PHO00004.JPG written' 'Stopped after Report { lines: [1-9][0-9]*, fed: 80,' 'print Err(Stopped)' 'torch on' 'lens Selfie' 'page menu' 'torch off'
if ours nocard; then
    # held from 18.0 to 18.85, off at 19.0; the shorter one before must not
    sed -n 's/^\[uart *\([0-9]*\)\..*apx: power off.*/\1/p' emu-out/nocard.log | grep -qx 19 || echo 'PROBLEM: nocard: not off at 19 s'
python3 - <<'P' || echo 'PROBLEM: nocard: no falling notes at the end'
# the last 0.3 s that sound: 1047 and 784 Hz, to be heard, one after the other
import array, wave
w = wave.open('emu-out/nocard.wav')
rate, samples = w.getframerate(), array.array('h', w.readframes(w.getnframes()))
while samples and abs(samples[-1]) < 60:
    samples.pop()
def pitch(end, length=0.06):      # from so many seconds before the end
    part = samples[len(samples) - int(end * rate):][:int(length * rate)]
    return max(part) > 1000 and sum(a < 0 <= b for a, b in zip(part, part[1:])) / length
assert 940 < pitch(0.27) < 1150 and 700 < pitch(0.15) < 870, (pitch(0.27), pitch(0.15))
P
fi
expect nocard 'card: NoCard' 'page settings' 'settings not saved' 'page photo' '1 photo(s) lost: NoCard' 'apx: power off' 'power-off sequence sent'

expect play 'PHO00002.JPG written' 'page play back' 'play back: 2 files' 'PHO00001.JPG deleted' 'Stopped after Report { lines: [1-9]' 'page menu'
expect video 'page video' 'video zoom 1.1' 'recording MOV00001.AVI' 'torch on' 'video zoom 1.9' 'MOV00001.AVI: [0-9]* frames' 'page play back' 'play back: 1 files' 'playing /VIDEO/MOV00001.AVI' 'played to' 'MOV00001.AVI deleted' 'page menu'
expect home 'autostart: no APPS/autostart.elf' 'page applications' 'broken.elf not started: Damaged' 'starting demo.elf' 'back to the camera application' 'camera: build' 'page applications'
expect hidden 'page applications' ' 1 applications' '1 hidden applications shown' 'starting demo.hidden' 'VPC-DEMO: MENU' 'back to the camera application' 'camera: build' 'page applications' ' 1 applications'
expect clock 'camera: page clock' 'camera: clock 2026-12-24 12:00' 'alarm: edit 07:00 on=0 days=0' 'alarm: next 2026-12-25 08:00, chip set: true'
expect ring 'alarm: next 2026-12-24 12:01, chip set: true' 'alarm: ringing at 12:01, [01] s late, chip pending true' 'alarm: snoozed to 12:10, chip set: true'
expect stopalarm 'alarm: ringing at 12:01' 'alarm: stopped, off' 'paper: [1-9][0-9][0-9]* dot rows'
expect unanswered 'alarm: ringing at 12:00, from the start' 'alarm: unanswered' 'alarm: snoozed to 12:11, chip set: true'
if ours unanswered; then
    ! grep -q 'unused for' emu-out/unanswered.log || echo 'PROBLEM: unanswered: turned off while ringing'
fi
expect armedoff 'alarm: next 2026-12-24 13:00, chip set: true' 'unused for 1 min' 'apx: power off'
expect bare '1 applications' 'starting demo.elf' 'watchdog control = 0x39' 'restarting from the flash' 'PSRM:'
expect flash '2 applications' 'starting demo.elf' 'watchdog control = 0x39' 'restarting from the flash' 'PSRM:'
expect again 'FLASHBOOT: program loaded' 'camera: build' '1 applications' 'starting demo.elf' 'VPC-DEMO: MENU' 'back to the camera application' 'camera: build'
if ours again; then
    ! grep -q 'restarting from the flash' emu-out/again.log || echo 'PROBLEM: again: the return was a restart'
    ! sed -n '/back to the camera application/,$p' emu-out/again.log | grep -q 'backlight off' || echo 'PROBLEM: again: the screen goes dark on the way back'
fi
if ours again; then
python3 - <<'P' || echo 'PROBLEM: again: the face does not stay on the screen'
from PIL import Image
face, end = (Image.open(f'emu-out/again-{n}.png').convert('RGB') for n in ('face', 'end'))
assert face.tobytes() == end.tobytes() and len(set(face.getdata())) > 8
P
fi
expect woken 'alarm: ringing at 12:00, from the start' 'alarm: stopped, off'
expect rebooted 'alarm: next 2026-12-25 11:58' 'camera: build'
if ours rebooted; then
    ! grep -q 'alarm: ringing' emu-out/rebooted.log || echo 'PROBLEM: rebooted: rings again'
fi
expect alarmwake 'cold start: supplies were off, chip not set up, alarm pending' 'alarm: ringing at 12:00, from the start, 30[0-9] s late, chip pending true' 'alarm: snoozed to 12:09'
expect stale 'alarm: next 2026-12-25 11:55' 'camera: build'
if ours stale; then
    ! grep -q 'alarm: ringing' emu-out/stale.log || echo 'PROBLEM: stale: rings'
fi
expect midnight 'page photo' 'new year in 3' 'new year in 1' 'happy new year'
expect midnight 'PHO00001.JPG written'
expect festive 'PHO00001.JPG written' 'PHO00002.JPG written' 'recording MOV00003.AVI' 'longest wait between two pictures'
expect warn 'alarm due' 'alarm due' 'camera: starting demo.elf'
expect films 'play back: 2 files' 'MOV00002.AVI: Film vide' 'MOV00001.AVI: Film illisible'
expect auto 'camera: build' 'autostart: APPS/autostart.elf' 'starting AutoStart.ELF' 'VPC-DEMO: MENU' 'back to the camera application' 'camera: build' 'autostart: not after a program'
if ours auto; then
    [ "$(grep -c 'starting AutoStart.ELF' emu-out/auto.log)" = 1 ] || echo 'PROBLEM: auto: the program was not started exactly once'
fi
expect auto-skip 'camera: build' 'autostart: skipped, PRINT is held'
if ours auto-skip; then
    ! grep -q 'camera: starting AutoStart' emu-out/auto-skip.log || echo 'PROBLEM: auto-skip: started with PRINT held'
fi
expect auto-power 'autostart: PRINT calls it off' 'autostart: APPS/autostart.elf' 'VPC-DEMO: MENU'
if ours auto-power; then
    ! grep -q 'back to the camera application' emu-out/auto-power.log || echo 'PROBLEM: auto-power: the press before the program ended it'
fi
expect auto-broken 'autostart: APPS/autostart.elf' 'autostart.elf not started: Damaged' 'page menu'
expect short 'recording MOV00001.AVI' 'MOV00001.AVI has no picture: removed'
if ours short; then
    ! python3 $ROOT/emu/tools/mkfat32.py --list emu-out/card-short-after.img | grep -q 'MOV0' || echo 'PROBLEM: short: the empty film is still on the card'
fi
expect format 'page settings' 'card formatted' 'settings saved' 'play back: 0 files'
expect usb 'live disk: on, read only' 'locking the medium in: refused' 'disk is write protected' 'page computer' 'page usb disk' 'blocks lent to the computer' 'live disk: on, writable' 'disk is writable' 'locking the medium in: accepted' 'wrote 8 blocks and read them back: same' 'eject: done' 'back from the computer, .* 8 written, 0 errors' 'page menu' 'disk is write protected'
expect webcam 'apx: live disk: on' 'opens the video' 'page webcam' 'camera: webcam' 'of the disk in the middle of a frame' 'frame 640x480 of' 'video zoom 1.1' 'lens Selfie' 'webcam over' 'page menu'
expect both 'page usb disk' 'disk is writable' 'opens the video' 'camera: webcam' 'blocks in the middle of a frame and read them back: same' 'frame 640x480 of' 'live disk: on, read only' 'back from the computer, .* 0 errors' 'page menu' 'disk is write protected'
expect resume 'playing /VIDEO/MOV00001.AVI' 'played to'
if ours resume; then
    python3 ../apx/tools/check_resume.py check emu-out/resume.wav > emu-out/resume.txt || true
    grep -q '^problems: none' emu-out/resume.txt || { echo 'PROBLEM: resume:'; cat emu-out/resume.txt; }
fi
for film in seek cut; do
    ours $film || continue
    expect $film 'playing /VIDEO/MOV00001.AVI: ' 'film at [1-9][0-9]* ms' 'film at [1-9][0-9]* ms' 'film at 0 ms' 'film at [0-9]* ms, paused' 'played to'
    python3 ../apx/tools/check_resume.py check emu-out/$film.wav emu-out/$film.log > emu-out/$film.txt || true
    grep -q '^problems: none' emu-out/$film.txt || { echo "PROBLEM: $film:"; cat emu-out/$film.txt; }
    paused=$(sed -n 's/.*film at \([0-9]*\) ms, paused.*/\1/p' emu-out/$film.log | head -1)
    python3 ../apx/tools/check_resume.py picture emu-out/$film-paused.png $((${paused:-0} / 100)) > emu-out/$film-picture.txt || true
    grep -q '^problems: none' emu-out/$film-picture.txt || { echo "PROBLEM: $film:"; cat emu-out/$film-picture.txt; }
done
expect thm 'PHO00001.JPG written' 'longest wait between two pictures' 'played to' 'Stopped after Report .*refusals: [1-9][0-9]*, refusal: Some(Value(1023))' 'Thermistor after Report { lines: [1-9]' 'message: .*(THM)'
if ours thm; then
    grep -a -q 'print Err(Thermistor)' emu-out/card-thm-after.img || echo 'PROBLEM: thm: no log on the card'
fi
expect hold 'zoom 4.0' 'zoom 3.9' 'clock set to DateTime { year: 2034, month: 11, day: 24,'
expect hdr 'camera: hdr on' 'settings saved' 'hdr: shots in .* merged in' 'PHO00001.JPG written' 'hdr: shots in' 'PHO00002.JPG written' 'zoom' 'hdr: shots in' 'PHO00003.JPG written' \
    'lens Selfie' 'hdr: shots in' 'PHO00004.JPG written' 'camera: hdr off' 'PHO00005.JPG written' 'camera: hdr on' 'page settings'
if ours hdr; then
    [ "$(grep -c 'hdr: shots in' emu-out/hdr.log)" = 4 ] || echo 'PROBLEM: hdr: not four HDR photos'
fi
if ours hdr; then
    [ "$(grep -c 'lens Selfie' emu-out/hdr.log)" = 1 ] || echo 'PROBLEM: hdr: the lens changed when M was held'
fi
expect hdr-print 'hdr: shots in' 'PHO00001.JPG written' 'Stopped after Report { lines: [1-9]' 'hdr: shots in' 'PHO00002.JPG written'
expect plugged 'screen off'
if ours plugged; then
    ! grep -q 'unused for' emu-out/plugged.log || echo 'PROBLEM: plugged: powered off with a computer connected'
fi

# the printed photo: what the head got is the page in memory
if ours photo; then
    python3 ../apx/tools/check_head.py emu-out/photo.head --buffer emu-out/page.raw --lines 512 --least-lines 24 --cap 201 --base 177 > emu-out/photo.head.txt || true
    grep "^problems" emu-out/photo.head.txt || echo "PROBLEM: no head check"
fi
if ours keys; then
    grep -q '^keys: as expected' emu-out/keys.txt || { echo 'PROBLEM: keys:'; cat emu-out/keys.txt; }
fi
