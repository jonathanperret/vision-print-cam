# What is known of the SoC (AppoTech JT5295)

These notes come from the C SDK our programs were built on until 2026-12-24, [matu6968/appotech-sdk](https://github.com/matu6968/appotech-sdk) (by matu6968, MIT licence, [LICENSE](LICENSE); its folder `research/`, copied from [our fork](https://github.com/jonathanperret/appotech-sdk/tree/vision-211646)); `rust-sdk/jt5295` took its
place. **They are about two other cameras with this SoC** (the Action Vision, and in `silvergear/` the Silvergear), reverse engineered and in places guessed: the reference for ours is its stock firmware (`../stock-211646.dis`). File names
of C sources, tools and Ghidra scripts in them are those of that repository. The text below is its author's.
We changed eight lines of the notes: two each in `battery-spi.md` and `spi-boot-recovery.md`, one each in `display-dma.md`, `sd-write.md`, `watchdog-power.md` and
`silvergear/printer-initialization-20261107.md`. The others are as matu6968 wrote them.

# Research notes

Hardware findings, register evidence and the Ghidra scripts (`*.java`) used to produce them.

The raw evidence these reports cite — acceptance and audit JSON, live-test logs, captures
(PNG/NV21/WAV), flash and RAM dumps, disassembly listings — was removed before publication to keep
the repository small. File names that appear in the reports without a link refer to those removed
files; the conclusions and the procedures that produced them are in the text. To re-create any of
it, run the corresponding script from `../tools` against a camera (the README of the SDK lists the
commands) or the Ghidra scripts here against your own flash dump.

Your own chip backup is not part of the repository: keep a dump of the stock SPI flash
(`apxtool rom-rescue dump` or `apxtool flash read`) before installing an SDK image.

Names such as `flash.bin.golden`, `original.bin` and `spi-before.bin` in these reports are the author's own flash dumps, taken
from the camera before and during the work; they are not published (they hold the owner's saved photos).
[`dumps/flash.bin`](https://github.com/matu6968/Action_Digital_Kids_Camera_DOOM/blob/main/dumps/flash.bin) in the DOOM port is the
same stock application with the photos removed. Photos named in the reports (`IMG_2026....jpg`, `2026....jpg`) are not included either.
