# The launcher: history

Moved here from [its README](../../rust-sdk/launcher/README.md) on 2026-12-26, as it was written. Not instructions.

The launcher replaced the SDK's C example `sd-boot`.

## On the camera

Ran on the camera (2026-12-24, build `375b02571cae286a`), over USB and from the clip, with one 2 GB FAT32 card: all eight programs read with the right
checksum, `demo` under a long name, `doom` and `DRIVE.ELF` started. The build before it, with the same card code, reported "no card" when the card was pulled out and listed the
programs again once it was back. The build `25937a2b927931bd` ran the same day (owner): back to the list from `hello`, `doom`, `windup`, `pd1000` twice in a row and after a print in `DRIVE.ELF`, from the clip too; the USB link
answered after a return; with the card out the camera turned off; no old picture seen when a program starts. The build `4616a67e310e2c5e`, with the kernel at the top of the RAM and the programs' pictures,
ran the same day (owner): from the clip, eleven programs with their pictures, back to the list from `windup`, `doom` and `camera`. Not tried on the camera: other cards, FAT16, `AUTOBOOT.TXT`, a card pulled out during a read. The list moves at 30 frames per second, with 23 ms of work each, 14 of them the conversion of the picture (`tools/apxd.py logs` gives the
same figures on the camera). Whole files are checked while the list is on the screen and nothing moves.

Card driver: the kernel's former driver did suit a real card on the camera (above); the present one has not run there.

The programs' pictures: when this was written, tried in the emulator only.

## Starting at power-on (removed)

A hook in the flash that started the C launcher from the card at power-on, or else the stock firmware, was built and tried in the emulator
only. It is in Git up to commit `08c640c`, in `sdboot/` (`README.md`: the design, the free flash space, the recovery). It needs a launcher
that can start cold, which this one cannot. The SD driver's pins and the stock firmware's own updater are described in
`re/sd-pins.md` and `re/stock-updater.md`.
