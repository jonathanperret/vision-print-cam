# emu: the camera emulator in Rust, native and in a web page

The emulator of the Vision Print Camera 211646 (AppoTech JT5295). It runs our RAM images unmodified: DOOM and the Rust programs,
with bench models for what those touch, including a thermal head that draws
the printed paper. One core crate serves two front ends: a headless command line used for checking, and a WebAssembly build shown by a
small static page. Nothing here talks to USB or to the real camera.

## Run a program

Build once (`cargo build --release -p vpcemu`, from `emu/`), then, with `vpcemu` standing for `emu/target/release/vpcemu`:

    vpcemu --ram 02000000:code.bin --entry 02000000 --seconds 5 --shot 4:screen.png      # bytes at an address (hexadecimal), and where to start
    vpcemu --ram 02000000:code.bin --ram 02001000:bytes.bin --entry 02000000             # --ram as often as there are pieces
    vpcemu FILE.elf --seconds 5 --shot 4:screen.png                                      # a program file of this project (not any ELF file)
    vpcemu --help                                                                        # every option

- To build a program from assembler, the GNU binutils for this CPU are enough: `apt-get update && apt-get install -y binutils-or1k-elf` on Debian or Ubuntu, then the three commands of
  [docs/hardware/soc/programs.md](../docs/hardware/soc/programs.md#building-code-for-this-cpu), which has a first program whole.
- The program is started as the BootROM's USB loader starts one on a camera that ran the firmware it was sold with: at 96 MHz, the PSRAM running, the
  watchdog running (1.8 s). **The backlight is dark**, and the UART's divider is the one for 144 MHz: [below](#run), "What a program started in RAM finds".
- There is no window. The run ends after `--seconds N` emulated seconds (10 without the option); `--shot T:FILE.png` writes the screen as it is at T seconds (as often as wanted).
  A black picture: the log says half a second after the first frame what keeps it dark.
- **Everything is on stderr**: the text the program sends by the UART as `[uart  TIME] text`, a line at a time, and the emulator's own log as `[emu  TIME pc=ADDRESS] ...`,
  which says what the program did that cannot work, or that the emulator does not know. Read it first when something is missing.
- `-v` and `-vv` log more; `--wav FILE` writes the sound; `--key T:NAME:D` presses a key. With neither a program nor `--entry` the camera is switched on and boots its flash, the stock firmware.

## Layout

| Path | What |
|---|---|
| [core/](core/src/lib.rs) | `vpc-core`: CPU ([cpu.rs](core/src/cpu.rs)), SoC registers and peripherals ([soc.rs](core/src/soc.rs)), panel ([panel.rs](core/src/panel.rs)), RAM launch ([launch.rs](core/src/launch.rs)), the experiments' bench models and the paper ([lab.rs](core/src/lab.rs)), the power-on and the stock firmware ([stock.rs](core/src/stock.rs), its JPEG decoder [jpeg.rs](core/src/jpeg.rs)). `no_std` + `alloc`, no dependencies, no platform code: log lines, UART lines and audio samples leave through the `Host` trait |
| [cli/](cli/src/main.rs) | `vpcemu`: headless command line with scripted keys and screenshots, the bench models; its own small PNG writer ([png.rs](cli/src/png.rs)) |
| [wasm/](wasm/src/lib.rs) | `vpc-wasm`: the core behind about thirty plain C-ABI exports, and the page's memory card ([card.rs](wasm/src/card.rs)). No wasm-bindgen, no imports |
| [web/](web/index.html) | The page: [index.html](web/index.html), [style.css](web/style.css), [app.js](web/app.js) (screen, keys, pacing, fetching the image), [vpc.js](web/vpc.js) (glue to the module, shared with the node check), [audio-worklet.js](web/audio-worklet.js). No framework, no bundler. `web/vpc.wasm` and `web/assets/` are build products and git-ignored |
| [build-web.sh](build-web.sh) | Builds `web/vpc.wasm` |
| [copy-assets.sh](copy-assets.sh) | Copies the programs the page offers, as built (`--all`: stops if one is missing), the files for their memory cards and the flash dump into `web/assets/` |
| [serve.py](serve.py) | Local server on 127.0.0.1 with auto-reload |
| [tools/](tools/check-equivalence.sh) | [scramble.py](tools/scramble.py) (a flash or card image, scrambled as the BootROM reads it). The checks: [session.sh](tools/session.sh) (the scripted session), [run-session.sh](tools/run-session.sh), [compare.py](tools/compare.py), [session.ref](tools/session.ref) (its recording), [node-run.mjs](tools/node-run.mjs), [check-equivalence.sh](tools/check-equivalence.sh), [program-check.mjs](tools/program-check.mjs), [browser-check.mjs](tools/browser-check.mjs) |
| [shots-stock/](shots-stock) | Screenshots of the stock firmware |

The camera's BootROM is built into the emulator, native and in the page, from `../dumps/bootrom.bin` and `bootrom-hidden.bin`. It is third-party: this repository's
licence does not cover it ([dumps/README.md](../dumps/README.md)). With no program given it boots the flash dump, a file; programs do not need that one: without it the flash reads `ff`.
With `--no-bootrom` the BootROM area reads zero and a jump into it stops the emulator.

## Build

Needs Rust (1.100 here) and, for the page, the `wasm32-unknown-unknown` target (`rustup target add wasm32-unknown-unknown`).
No crates are downloaded: the workspace has no dependencies outside itself.

    cargo build --release -p vpcemu     # native: emu/target/release/vpcemu
    ./build-web.sh                         # wasm: emu/web/vpc.wasm (about 440 KiB)
    ./copy-assets.sh                       # the programs and dumps into emu/web/assets/

(all three from `emu/`). The programs themselves are not built here: `cargo vpc build` and `make -C doom/image` do it. Without them the page has only the demo
(`?prog=demo`), from `images/`, and the stock firmware.

## Run

The emulator starts the camera with what it is given: the contents of the flash, of the RAM, and an entry point. A program's `.elf` file
gives the last two. Nothing in the emulator is particular to one program.

    target/release/vpcemu ../images/demo.elf --shot 4:/tmp/demo.png
    python3 tools/mkfat32.py /tmp/card.img APPS/doom1.wad=../doom/image/build/doom1.wad
    target/release/vpcemu ../doom/image/build/doom.elf --sd /tmp/card.img --seconds 9 --shot 6:/tmp/title.png --key 6.5:PRINT:0.2 --shot 8:/tmp/menu.png
    target/release/vpcemu --seconds 6 --shot 5:/tmp/menu.png        # switched on: the BootROM boots the flash, here the stock firmware

| Option | What |
|---|---|
| `FILE.elf` | RAM contents and entry point of a program (whatever the file's name), started in the state the BootROM's USB mode leaves. A damaged file, or one for another camera, is refused |
| `--ram ADDR:FILE` | More initial RAM contents, address in hex (repeatable) |
| `--entry ADDR` | Where to start (default: the program's) |
| `--flash FILE` | Contents of the flash (default `dumps/stock-flash.bin`; the file is never written) |
| `--ram-at T:ADDR:FILE` | Put a file in RAM while the program runs, as over the USB debug link |
| `--panel-reset` | With a program or `--entry`: the panel is as its reset leaves it (asleep, the display off, 18-bit pixels, none of the maker's set-up), not as the stock firmware leaves it. To test a program's own set-up of the panel, whether or not it pulls the reset line |

**What a program started in RAM finds, and why that is not the strict test.** A `FILE.elf` or `--entry` start stands for a launch over USB on a camera that was running the firmware it was
sold with: the PSRAM runs, the supplies are on and the PMIC told to keep the camera on, the flash's, the card's and the screen's pins and clocks are set,
the sensors have their supply, timer 0 runs, the sound's filter is loaded, the on-chip RAM holds the BootROM's copies of the factory words,
the clock is set. **The panel** has had the stock firmware's commands: it is awake (`11`), on (`29`), inverted (`21`), with 16-bit pixels (`3a 55`), its own order (`36 00`) and its TE pulses (`35`);
**the backlight is dark** (PMIC register `0x54` = `0x21`), so nothing shows until the program lights it. The backlight is **measured**: read on the camera in the loader, six times
(`logs/lcdprobe-*.json`). The panel's state is **inferred**, since the panel answers no read: those are the last commands of the stock firmware's table, the firmware has no other way to send
the panel a command (its switch-off routine has no table in this camera's flash), it pulls the reset line in its set-up only, and its hand-over to the loader sends nothing; run here to its menu, the
stock firmware has the panel so (`cargo test -p vpc-core the_stock_firmware_leaves`). `--panel-reset` starts with the panel as after its reset instead. **The UART** is on, on no pin, with the
stock firmware's divider, 1249, which at the loader's 96 MHz gives 76800 baud (the log says so at the first byte). So a program that leaves out a step of a set-up can pass here and fail when
it is the first to run: one that sends a picture and lights the backlight shows it here without `11` and `29`, and so it would on a camera launched over USB, if the inference is right, but not
from the flash. **Do every step.** **The strict test is a start from the flash or from a card**:
make a boot image of the program (`docs/hardware/soc/programs.md`) and give it with `--flash IMAGE` or `--sd IMAGE` and no program; the chip then starts from its reset, with every
register 0 (most reset values are not known: **invented**), no PSRAM, no supplies, the panel as after its reset (asleep, the display off: **inferred**, the camera was off),
and whatever the program does not set up is missing. There is no option that starts a
`FILE.elf` in a bare chip: its code lies in the PSRAM, which a bare chip has not started, so that state cannot exist on a camera.

**A log line that names a register gives its name in the [hardware reference](../docs/hardware/soc/registers.md) and its number**: `read of unmodelled SPR UART0_BAUD (9084)`. The names are in `core/src/regnames.rs`, which `tools/registers.py write` makes from `docs/hardware/registers.toml`; a number with no register in the reference is printed alone.

Without a program or `--entry` the camera is switched on (next section). Times are emulated seconds; the program's UART console and the emulator's log go
to stderr. Other options: `--seconds N` (default 10; the emulator opens no window and ends then), `--skip FROM:TO` (repeatable: while a program only waits, time passes ten times faster than the CPU works, so a minute costs a few seconds; not where it draws, prints, writes or counts its frames), `--flash-skip` (the time the flash takes to erase or program passes when the program asks whether it is ready), `--key T:NAME:D`, `--shot T:FILE.png`, `--shot-every S:PREFIX`, `--wav FILE` (the loudspeaker's samples, 16 bits, one channel, **at the rate the program first plays sound at**: the silence before it is counted as time and written at that rate. If the rate changes later, by another code or another CPU clock, the file keeps its rate and what follows is brought to it by repeating or leaving out samples, so times stay right and the pitch is the one heard; stderr says so once, and gives the file's rate at the end), `--scale N`,
`--no-flash` (an erased flash), `--ram-zero` (RAM starts at zero instead of noise), `-v`, `-vv`, `--bootrom FILE`,
`--no-bootrom`, `--root DIR` (the project folder, otherwise found from the program's path), `--uart-pin` (show only the UART text that leaves
the chip by a pin, as a cable on the camera's PA7 would: by default all of it is shown, since our programs give the UART no pin and print for the emulator; the log says once when text has no pin), `--trace` (after each screenshot: cycle
count, PC, hashes of picture, RAM and registers), `--register-names` (prints every register's number and name, and ends) and `--dump ADDR:LEN:FILE` (memory at the end; **ADDR and LEN are both hexadecimal**, with or without `0x`, so `--dump 2000000:100:f.bin` writes 256 bytes). **`vpcemu --help` lists every option** (`vpcemu` alone does not: it switches the camera on and boots the stock firmware; an option it does not know gives the list too).
Keys held together: `--ladder own` (default since 2026-12-23: each key has its own resistor, as **measured on the camera**,
[`re/keys/README.md`](../re/keys/README.md); every measured pair and triple comes out within 3 counts, `cargo test -p vpc-core`), `last` (the key pressed last
wins: the behaviour before, used by the recorded session) or `chain` (not this camera). `--key-noise N`: N counts of noise. `--key-camera second`: the values of the second
camera (UP 133, SHUTTER 254, BACK 512, M 705, PRINT 787.1, DOWN 915, **measured** by our calibration, 2026-12-25; its POWER is the first's). `--key-value M=690` (repeatable): that key alone
reads 690, for a camera whose resistors are a little different. On the page: `?keys=second` or `?keys=UP=133,M=690`. A key changes at its own time, not at the next millisecond.
`--key-bounce measured|always|never`: presses whose contact opens again from 0.20 to 0.26 ms after the press; `measured`, the default, is 1 in 27
(2 of the 54 presses recorded on the second camera, no release: [settling.csv](../re/keys/settling.csv)); which ones is **invented**. The web page keeps
`last` for programs that read one key at a time, because rolling from key to key is easier on a computer keyboard; DOOM, Sunday Drive and Windup Post use `own`; `?ladder=own` for the others.

`tools/stock-tour.sh OUTDIR` takes the stock firmware through its main menu, viewfinder and pages.

### Power-on (no program given): the BootROM

The CPU starts at its reset address and runs the BootROM (built in; `--bootrom` for another file), its hidden first KiB
included: what runs there is apart, in [bootrom-hidden.bin](../dumps/bootrom-hidden.bin) (built in too; `--bootrom-hidden` for another). The
ROM's own loop tries the start-up sources in turn; the log names each (`BootROM: start-up source 5, the flash`).

| Flash | Card (`--sd`) | What happens here |
|---|---|---|
| valid | any | source 5, the flash, starts, as on the camera |
| invalid (`--no-flash`, or `--flash` with no `BLDR` header) | with the same header in its first sector (tried with the stock flash image as the card; the ROM also looks at the start of each partition and finds it there, but this image then asks for the card's sector 1, not the partition's, and hangs) | 5, 4 (the flash again), 3 (the flash on other pins), 2: the card starts. **Not seen on a camera**: it is what the ROM's code does here |
| invalid | none, or nothing to start on it | 5, 4, 3, 2, 1: the USB loader, which waits. The whole way was **not seen on a camera** either |

`--restart` goes the same way after a watchdog reset that a program asks for. `--boot-card` goes straight to the card's routine, whatever is in the flash (not what the camera does).

| Part | Basis |
|---|---|
| The instructions of `0x100000..0x1003ff` | encoded from [the listing](../re/bootrom-hidden/listing.txt), that is from what each word was **seen to do** on the camera; not a dump. A test repeats the 1,031 usable runs made on the camera by `sweep.py`: same place, registers, flag and memory. Loads read zeros there, as on the camera |
| `0x100054`, `0x100074` | an `l.rfe`, as seen on the camera: it goes where SPR `0x40` points. The exact word, `0x24000000`, is **inferred**: it is that of the one `l.rfe` in the readable ROM's code. That SPR `0x40` then reads `0x100010` was seen there after an `l.rfe` outside an interrupt; that it does after every `l.rfe` is **inferred** |
| `0x100058`, `0x100070`, `0x100078` | on the camera they change nothing. The exact word, `0x15000000` (`l.nop`), is **inferred**: all six `l.nop` of the readable ROM are that. `0x100070` is the weakest of these guesses ([why](../re/bootrom-hidden.md), "Exact words"). `0x10006c`, not understood either, runs as the call it was seen to be, to an address with nothing at it. The write at `0x10037c` (watchdog) was deduced on the camera, not seen in the register |
| Reset address `0x100010` | **inferred**: the exceptions' place in the ROM (SPR `0x18` bit 14 clear), offset `0x10`, whose jump goes to the reset stub |
| `0x8878` = `7fff`, `0x8808` = 0 at power-on, so sources 9 to 6 (serial port and others) are left out | read on the camera from a program in RAM, so after the ROM had run; sources 9 to 7 were seen to be left out there |
| Other registers at power-on (0), and the CPU's clock then (96 MHz, whatever `0x8848` and `0x8850` hold) | **invented** |
| `0x9940..0x9948`, a port from which the ROM reads three words, the first of them its key | the exchange is read in the ROM; the words are those of the one camera they were read on (measured there from the ROM's copies: `0`, `43`, `ce000000`), so the copy at on-chip `0x4fa8` is `43` and the battery's reference 804; that every camera has them is **invented**, as is that they come at once (`--spr 9940=V` gives V for all three) |
| `0x9268`, `0x9264`, bit 5 of `0x9000`: the flash's key | with the bit set, what comes in from the flash is XORed with a shift register, as **measured on the camera** ([how](../re/bootrom-hidden.md), "What the flash key does"). Whether what is sent to the flash changes too was not tried: here it does not (**invented**). The stock flash does not use the key |
| A program stored scrambled (header flag bit 7; images made by [tools/scramble.py](tools/scramble.py)) | how the ROM makes the key and when it sets it: **read in the ROM** ([how](../re/bootrom-hidden.md), "How a scrambled program starts"). It starts from the flash because the word at `0x10017c` is `l.andi r4,r4,3`, **seen on the camera**; the tests also run the word first listed, with which it does not. A scrambled start itself was **not tried on a camera** |
| The key and the card | the ROM sets the key around the card's reads too, but the card's data does not go through it: **measured on the camera** (`re/bootrom-hidden/cardkey.py`) |
| The check sum of the program loaded (`0x9260`, wanted when bit 7 of the header's byte `0x39` is set) | **not modelled**: how the chip computes it is not known, so the register is storage and reads what was last written there, 0 after a reset. A header that asks for the check starts here only if the sum it names is that value; the stock header does not ask |
| The panel's refresh rate, command `b1` | **not modelled**: a TE event comes every 624 ticks whatever the setting, and the wrong pictures of the divider `05` do not show ([screen](../docs/hardware/camera/screen.md#timing)) |
| The flash on other pins (`0x8344` bits 21:20 = 2) | nothing there: `ff`. **Inferred** from the ROM's tables |
| The ROM's flash commands `ff`, `0f` and `0x13` before it reads the header | those of a NAND flash (reset, status, load a page: **read in the ROM**, `flash_start` in [bootrom.md](../docs/hardware/soc/bootrom.md)), sent to whatever chip is there. The flash here is the camera's NOR chip, which is taken to ignore them (**inferred**; its answer does not matter to the ROM): it does nothing and answers `ff`, and nothing is logged when the ROM sends them. Any other command the flash model does not know is logged once, whoever sends it |
| A sector the ROM passes over | the log says why, from the bytes the ROM compares (**read in the ROM**, `start_from`): no `02 00` and `BLDR` at `0x002`; no `55 aa` at `0x1fe` nor at `0x00e`; the sum of the 512 bytes not 0 with bit 2 of byte `0x00a` clear. A header that names no read command (`0x03f`) is not passed over: the ROM enters what it could not load, and the log shows the flash command `00` |

A program launched into RAM can call the BootROM too, and gets the same instructions, but for the USB loader's entry and the place it was launched from: those two
stop the emulator, as before. Started again that way through `0x100300`, the camera lacks the models of a power-on; the log says so.

### Stock firmware

Without other options that is what the flash holds: `dumps/stock-flash.bin` (`--flash`/`--root` say where
it is), and the emulator runs the camera's own firmware: boot logo, **main menu with its six icons, keys moving the selection, the live
viewfinder** in the photo and video pages, the Play Back, Settings, Game and Music pages. What each part rests on is in the header of [core/src/stock.rs](core/src/stock.rs); in short:

| Part | Basis |
|---|---|
| CPU, SPI boot, timers, PMIC, ADC key ladder, UART, rotation engine 0x898c (its result and time measured on the camera, for every program; docs/hardware/soc/copy.md) | read from the stock code that drives them (addresses in the comments) |
| The PSRAM: it answers nothing until its controller is started, as the bootstrap in the flash does (reset let go by bit 0 of 0x8884, then 0xf800 = 1; 0xf860 then reads 3). Before that a store there is lost, a load gives 0, and a jump there stops the emulator, each with a line in the log | the sequence is read from the bootstrap (on-chip 0x15f4..0x1884). What an unstarted chip does on the camera is **not known**: lost stores and zeros are **invented**. The 23 timing values and the calibration loop (0xf818) are not judged, and the chip's answers (0xf844 = 13, 0xf848 = 8: "4MB pass") are **invented**, so that log line is no evidence of the chip fitted. A program launched into RAM finds the chip started |
| ADC (`0x9170`..`0x9178`): a conversion takes 11.5 us, 3.9 when it is started as soon as the one before has ended; busy (bit 6) at once and until then; the result is the old one meanwhile; bits 13 to 31 read 0; with bit 12, the channel of bits 11:8 at the end | **measured** (2026-12-25): the driver's reading 25.2 us, 13.9 of them its own wait, which the emulator gets by running it; 1000 readings in a row 4.0 us each; the same with dividers 71 and 127. Which conversions are short, and "as soon as" (within 1 us), are **inferred** from three timings: nobody has looked further |
| ... its ten bits are decided one after the other during the conversion, against the input of that moment | **inferred** from the odd readings recorded as a key changed: 896, 960, 511, 767 ([settling.csv](../re/keys/settling.csv)); `cargo test -p vpc-core readings_during`. The moment of each bit is **invented** |
| ... no interrupt, no free running (bits 5 and 8 are plain storage), and no settling of the input after a change of channel (the camera reads 729 to 1023 with no wait at all, right with a short one) | none found on the camera; the last is **not modelled** |
| Interrupt line 12 is always pending, whatever the ADC does; `0x480c` shows it when bit 12 of `0x4800` lets it through | **measured** in our programs (2026-12-25); in stock mode **inferred**. Lines 5 and 6 were pending too then: not modelled |
| Interrupts: line n on vector 0x50 when bit n of 0x4804 is 0, else on 0x80; 0x480c = 0 when nothing is pending | read on the camera (irqtests, 2026-12-23) |
| Interrupt entry in stock mode: only the vector's own enable bit is cleared, 0x80 goes first and interrupts a handler of 0x50, not the reverse; 0x480c bits 24..26 show what is served | measured on the camera (irqtests, 2026-12-23); still delivered at millisecond boundaries only (**invented**) |
| Panel TE period 624/32768 s (19.04 ms), for every program: the event (bit 4 of 0xa804) and the pulses on PE3 come at that period while the panel has them on and is awake; `--te-ms` gives another. An event acknowledged comes again at the next pulse, not for one gone by (**inferred**: it is an event of the line's rise), so a first wait lasts anything up to a period | measured on the real camera (preview-te); longer than the 11.8 ms of a frame transfer, as the stock driver needs |
| The free-running counter (0x9900..0x9908): 42 clears and starts it, 40 or 0 stops it, 0x9908 is the count, up to the limit in 0x9904 | the writes are read from the stock routine (0x0202939c); that it counts the CPU's clock is **inferred** from the 5 s the stock firmware waits by it |
| Sensor input interrupt (line 14: event bits of 0xb00c) | from the handler 0x0202efa8; the events themselves come from the bench's capture model |
| Hardware JPEG decoder (0xc000..): baseline 4:2:0 / 4:2:2, tables from 0x66400, output NV21, done at once, interrupt line 22 | the notes on the peripheral ([jpeg.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/jpeg.md)) and this camera's driver (0x02031c80..0x02032570); nearest-pixel scaling and the timing are **invented** (core/src/jpeg.rs). Shows the boot logo |
| Hardware JPEG encoder, first peripheral only: NV21 to a baseline 4:2:0 file, enlarged when the file's size is larger than the picture's; asked to reduce, it fails and says so; ratios that are not those of the sizes are said | the stock encoder (0x02032574..0x02032b24) and the notes ([jpeg.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/jpeg.md)); nearest-pixel enlarging, the failure and the timing are **invented** (core/src/jpeg.rs) |
| Frame start: 0xc800 bit 1 cleared when a frame starts, a start during a frame ignored | **invented**, from the driver (0x0202e26c, 0x02033a60); without it each TE pulse restarted the frame |
| Compositor (0xc800..), for every program: orders 0 to 5 and 7; the sizes 0xc810, 0xc820, 0xc928, 0xc92c, matching or not; the error when the pixels run out; the two overlays with palettes, opacity and packed runs, alone or on the picture, not turned by the order, spoilt or absent when they do not lie inside of what goes out; no scaling, whatever is asked | measured or seen on the camera (docs/hardware/soc/display.md). The twelve pages of `rust-sdk/compositor` look here as in their photographs, but for the cells named under "Unverified" |
| The run-length encoder (0xd000..), backwards too | result and time measured on the camera (docs/hardware/soc/copy.md); its interrupt, line 27, and its failure when there is no room: read from the stock code |
| Main picture smaller than the screen, its place at 0xc824 (stock Play Back page) | read from the values the stock firmware writes there; black beside it is **inferred** from the overlay alone, which stands on black |
| DMA copy channels 0x8900, 0x8910, 0x8920, for every program: control = 8 acknowledges, 1 switches on; source, destination at + 4, + 8; the length less one at + 0xc starts; bit 1 of the control when done | read from the stock code (0x02027834..); the overlay layer (status bars) stays empty without it. **Measured**: a copy whose source is the BootROM never ends and writes nothing. **Inferred**: a channel that is off copies nothing. **Invented**: done at once. All three are alike here; on the camera channel 2 did not copy as it was driven, unexplained |
| l.rfe gives back the compare flag and carry as well as the registers | OpenRISC ESR; without it random wrong branches switched the camera off |
| Camera, I2C sensors, frames: the bench's `--sensors --dvp --scene PICTURE` (a PPM gives colour) | **invented** (lab.rs); in stock mode `--sensors` hands the I2C bus to them |
| Supply at power-on | a start from the flash finds the PMIC as after a power-off (0x40 = 02, 0x44 = 10, from [spi-boot-recovery.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/spi-boot-recovery.md); the other bits the stock firmware sets are clear: **inferred**), and the lab sensors require PMIC 0x58 bit 3 and 0x40 bit 4. In stock mode they also require SPR 0x8868 bit 5 (supply output 0, [already on before the stock probe](../re/sensor/sensorid.md)). This dependency is **inferred**. A sensor asked less than 500 ms after supply output 0 comes on does not answer: **invented**, below the 525 ms that Julien Dorra's program waits on the camera. Prompted by Julien Dorra's report of a program whose sensors worked in RAM but not from the flash; which bit really feeds them is unknown. RAM launches start with the supplies and supply output 0 on, as after the stock boot. A sensor addressed without it is reported in the log |
| SD card: with `--sd IMAGE` the bench's card (invented) takes the SD registers; without, a card that never answers (bits 16 and 19 of 0x9880, as [sd.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/sd.md) records bit 19) | **invented** |

    tools/stock-tour.sh OUT      # needs target/release/vpcemu, python3, bc; writes OUT/menu.png, photo.png, ..., tour.png
    target/release/vpcemu --seconds 8 --sd card.img --sensors --dvp --scene scene.ppm \
        --key 2.6:DOWN:0.4 --key 4:SHUTTER:0.4 --shot 7:shot.png      # DOWN = next icon, SHUTTER = open, BACK = back

[tools/make_scene.py](tools/make_scene.py) makes a made-up scene, [tools/montage.py](tools/montage.py) tiles screenshots,
[tools/mkfat32.py](tools/mkfat32.py) makes the card. Debugging aids: `--pc-trace A,B,..` logs every execution of those
addresses with r2..r6, r9, r12, r15, r18, r20 and the first two words at r3 (slow: one instruction per step), `--wtrace` now
also lists the registers stock mode handles itself, `--code-trace FROM:TO:FILE` records the code lines the CPU goes through, for
`code-order` ([cli/src/bin/code-order.rs](cli/src/bin/code-order.rs): which functions miss the code cache, and an order of them that misses less;
used by [../rust-sdk/order.sh](../rust-sdk/order.sh)), `VPC_PROFILE_FROM/TO` limit `--profile` to a time window, `-vv` logs every
rotation job, `-v` every JPEG decode.

**Not working** (`tools/stock-tour.sh`): taking a photo or
recording (the stock firmware streams the sensor straight into a second JPEG peripheral at 0xb800, unmodelled; the capture model
rejects its 640 x 360 mode), zoom in the viewfinder (a green band), no sound check. Play Back shows "Pas de fichiers" with an empty
card. The web page's "Stock firmware" (`?prog=stock`) has no camera or card. No key press other than UP/DOWN/SHUTTER/BACK/M was
tried by the tour.

### Bench models and the paper

[core/src/lab.rs](core/src/lab.rs) holds the models the experiments needed, each off unless asked for; with none of them the emulator is
exactly the plain one (the DOOM session is unchanged). Most options can also be given as an environment variable:

| Option | Variable | Model | Basis |
|---|---|---|---|
| `--wtrace FILE` | `VPCEMU_WTRACE` | every register write: `time pc register old new` | bookkeeping |
| `--spr A=V,...` | `VPCEMU_SPR` | register start values (hex) on top of the loader state, or at power-on in a start from the flash (all 0 otherwise: **invented**) | bookkeeping |
| `--sd-eject T` | `VPCEMU_SD_EJECT` | the card is taken out at time T | it answers nothing from then on |
| `--sd-old 1` | `VPCEMU_SD_OLD` | a card from before SDHC (up to 1 GB): byte addresses, no CMD8 | from the SD specification |
| `--sd-busy N` | `VPCEMU_SD_BUSY` | the card is busy for N microseconds after each sector written and the command that ends a writing | **invented** |
| `--sd-stall N` | `VPCEMU_SD_STALL` | the card is busy for N milliseconds after every 500th sector written and at the end of every 50th writing, whose command (CMD12) is answered only then | the lengths (up to 347 ms) and the late answer (207 ms) were measured on the camera while filming; how often is **invented** |
| `--sd-fail N` | `VPCEMU_SD_FAIL` | one transfer in N ends with an error, without its data | **invented** |
| `--adc1 N`, `--adc1-at T:N` | `VPCEMU_ADC1`, `VPCEMU_ADC1_AT` | ADC channel 1 (the head thermistor) reads N (from T on; several such steps may be given) | a fixed value |
| (none) | `VPCEMU_IRQ=on,...` | interrupts for RAM images (`on` by itself as soon as a program lets them in, bits 1 or 2 of SPR 0x18): controller 0x4800..0x480c, the lines of timers 1..3, vectors 0x50 and 0x80 at the base in SPR 0x50, `l.rfe` (words in `core/src/irq.rs`). An interrupt or an exception that comes with bit 14 of SPR 0x18 clear ends the run, as the camera stops then (seen there; what the BootROM's vector does with it is not followed) | registers from the stock firmware; what the CPU does with registers, flags and enable bits as measured on the camera with `on`; the other words are invented variants; the delay to the handler is drawn from the figures measured with I8 (which interrupt is late is **invented**) |
| `--clock DATE` | (none) | the clock reads DATE at the start, as in `2026-12-31T23:59:00` | without it 2026-12-24 12:00, **invented** |
| `--alarm-wake` | `VPCEMU_ALARM_WAKE=1` | a start from the flash by the clock's alarm: marker `RTCA`, bits `21` of power register `58`, the alarm still pending | the first two from the stock alarm function (`0x02036228`); that it is still pending is **invented** |
| `--timer3` | `VPCEMU_TIMER3=1` | nothing any more: timers 1 to 3 count for every program (below, "Timers"). Still accepted | |
| `--paper-sensor MODE` | `VPCEMU_PAPER` | PA7 reads 0 while PB6 is high and there is paper: `present`, `none`, `out:T` | measured on the camera (printer2) |
| `--i2c W:R:V` | `VPCEMU_I2C` | an I2C device answering V for register R | **invented**; controller behaviour guessed from stock code |
| `--sensors`, `--sensor-log FILE` | `VPCEMU_SENSOR=1`, `VPCEMU_SENSOR_LOG` | two ID 39 sensors at 42, page register fd, power-downs PD1 and 0x8868 bit 12. **A sensor sends pictures when its timing registers (page 0, 08 to 29) hold the values of the stock table**, the 17 of them that the table sets; they are 0 after it wakes | **invented**. The rule too: of the sensor's registers only those are known to decide whether pictures come (a write to one stopped them on another camera, [research/camera-controls.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/camera-controls.md)); which ones start them is not known, so a program that writes the stock table gets pictures and one that writes something else is told why not |
| `--dvp`, `--dvp-ms MS`, `--dvp-stall N` | `VPCEMU_DVP=1`, ... | sensor input writing NV21 frames, when its clock runs (clock gate 27), the sensor's clock is on PD10 (pin mux 15 = 2), the data pins PD2..9, 11, 12, 14 are the peripheral's (0x810c) and inputs (0x804c), and the sensor sends. Bit 19 of 0xb008 clears at the sensor's next frame, also before the sensor input runs (bit 0 of 0xb000) | **invented**; the pins are those the stock firmware and our driver set. That the bit clears before the sensor input runs is **invented**: our driver waits 60 ms for it at that point and goes on either way. The scaler's 24 filter words are not judged: all 0, the log says so and the picture is made all the same |
| `--scene FILE` | | with `--dvp`: frames made from this 640 x 480 picture (binary PGM or raw luma: grey, chroma 128; binary PPM: with its chroma, nearest sample), box-averaged for the scaled path, mirrored | **invented** (rust-sdk/pd1000; the colour is new) |
| `--scene-at T:FILE` | | the same from emulated time T on, in grey: a camera that is moved. Several steps may be given | **invented** |
| `--selfie-scene FILE` | | the same for the selfie lens (sensor 1) alone; without it both lenses see `--scene`. The page does it too: its test scene shows a made-up face to the selfie lens, and choosing two picture files gives the second to it |
| `--usb DIR` | | a computer on the USB cable (core/src/usbhost.rs): the MUSB registers and packet RAM as a driver uses them, and a host that enumerates, asks the debug link, reads and writes a disk, takes video frames (written to DIR as JPEG) and sound (audio.raw), then stops as if unplugged. `--usb-reader`: treats a read-only disk as macOS does, and keeps reading it; `--usb-keep`: does not eject; `--usb-video T`: with a device that is a camera and a disk at once, opens the video at T seconds, for three pictures of each size, and uses the disk in the middle of a picture | the host follows the USB standards; the controller is **invented**; no timing, no errors |
| `--te-ms MS` | `VPCEMU_TE_MS` | the panel's TE event every MS, in place of the measured 19.04 | **invented** |
| `--head-log FILE` | `VPCEMU_HEAD` | 384-dot head: shift register on PD13/PD15, latch PB5, strobe PA9 with PB6; P/M/L/S/X event lines | **invented** (the usual interface, as the stock driver drives it) |
| `--paper FILE.png` | (`PAPER_STRIP=1` on the page) | the printed strip, written at the end of the run | **invented**, see below |
| `--sd FILE`, `--sd-out FILE` | `VPCEMU_SD`, `VPCEMU_SD_OUT` | an SD card on the SD0 controller (0x9880..0x98a4) holding the image FILE (whole card, sector 0 first: MBR or bare volume); `--sd-out` writes the card back at the end if the image wrote to it. A card to start from: `mkfs.fat -F 16 -C card.img 65536` makes an empty one of 64 MiB (the number is in KiB; tried with mkfs.fat 4.2), and a small image comes out FAT12 unless `-F` says otherwise: 4 MiB without it did. [tools/mkfat32.py](tools/mkfat32.py) makes one with files on it | **invented**, see below |
| `--boot-card` | | with no program: power-on starts in the BootROM's card routine (0x00103834) whatever is in the flash; the image is raw on the card, `--sd FILE` | the routine is the real one; the camera tries the flash first ("Power-on" above) |
| `--sram-noise` | | the chip's SRAM holds noise at power-on instead of zeroes | |
| `--guard-boot` | | with no program: the pin guard judges from power-on, as it does for our programs, not only after the stock boot | |
| `--restart` | | on a watchdog reset that a program asks for, the camera switches on again from the flash (default: the run ends). That the RAM, the on-chip RAM and the PMIC keep their contents is **invented**; the BootROM's start-up clears none of them |
| `--from-flash` | | FILE.elf is started as `rust-sdk/flashboot` starts it, with r7 = `SPIB` |
| `--flash-id HEX` | | what the flash chip answers to command `9f`: `5e4015` by default (read on this project's camera). Another 211646, Julien Dorra's, answers `856015` (their [DEVLOG.md](https://github.com/juliendorra/pocket-dimensional-1000/blob/main/DEVLOG.md)); our images built before 2026-12-23 refuse it. Only the identity changes, not the chip's behaviour |
| `--flash-ms E,P` | | the flash chip is busy E ms after a sector erase and P ms after a page program | 0 by default; the status bit is the chip's, the times are the caller's |
| `--flash-status HHHH`, `--flash-locked`, `--flash-fault ADDR:BIT:HOW` | | the chip's two status registers (block protection bits in the first stop programs and erases); a chip that ignores writes in silence; one bit that `wont-clear`, `wont-set` or is `weak` | **invented** ways of failing, to see what our writing code makes of them |
| `--flash-out FILE` | | at the end of the run, writes the 2 MiB flash as the firmware left it, only if the firmware programmed or erased something. Refuses the file the flash was loaded from and `dumps/stock-flash.bin` |

`VPCEMU_DUMP=ADDR:LEN:FILE` (LEN in decimal) is `--dump`. The paper: the stepper phases PD0, PE10, PA3, PE11 move it through the stock
half-step table (forward = paper out, as seen on the camera in printer3), one dot row (0.125 mm) per 4 half-steps; each strobe adds its
length to the dots latched at its start, on the row under the head; a dot is black from 4 ms of heating on, linearly lighter below (an
**invented** curve: only "more heat, darker" is assumed). The picture has dot 383 on the left and the first line on top: in that
orientation printer4's test pattern reads correctly, as the owner read the real print on 2026-12-20. Where the paper leaves the real
camera is not established; the page draws it coming out of the top.

The SD card (`--sd`): both the controller and the card are **invented**, written from the notes on the controller ([sd.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/sd.md), which decode
the stock firmware's use of it); nothing here was measured, so it shows that our driver, the file system and what sits on
them work against that reading of the hardware, not that the hardware behaves so. The register reading is in the "SD card"
section of [lab.rs](core/src/lab.rs): status bits in CONTROL (15 data done, 17 command done, 19 no reply, 20 DAT0 high, 22:21 the write
token, 10 = accepted), a mode in EVENT bits 2:0 sends the command, EVENT bit 4 starts a block and bit 5 with it makes it one sent to the card (read from the stock firmware), EVENT bits 15/17 acknowledge, short replies read from ARGUMENT, long
ones (CID, CSD) written to the LONG_RESPONSE address (SRAM 0x2000) with the bytes of each word reversed, one DMA block per arm, filled as
soon as the card has it (so CMD18's read-ahead fills at once). The card: SDHC whatever the size (block addresses, CSD version 2, size
rounded up to 512 KiB), answers CMD0/2/3/6/7/8/9/12/13/16/17/18/24/25/55 and ACMD6/13/41/51 (CMD6 grants high speed), never busy,
no timing, no CRC errors; anything else gets no reply. Writes change the copy in memory only. A transfer started with bit 1 of 0x9880 still set, as the set-up leaves it, is carried out, and the log says once that
whether it works so on the camera is not known ([sd.md](../docs/hardware/soc/sd.md#bit-1-of-0x9880-during-a-transfer)). With `-vv` every command and its reply is
logged; the end-of-run line counts commands and blocks. [tools/mkfat32.py](tools/mkfat32.py) makes a FAT32 image, with long names where needed, without mkfs.fat
(and lists one: `--list`). 

    python3 tools/mkfat32.py card.img APPS/pd1000.elf=pd1000.elf            # as APPS/autostart.elf it starts hands-free
    target/release/vpcemu ../rust-sdk/camera-app/build/camera.elf --sd card.img --seconds 14 --key 3:DOWN:0.1 --key 3.4:DOWN:0.1 --key 3.8:DOWN:0.1 --key 4.3:SHUTTER:0.2 --key 6:SHUTTER:0.2 --shot 13:pd1000.png -v

(pd1000 itself also wants these bench models: `VPCEMU_SPR` as `PD1000_LAB` in [web/app.js](web/app.js), `VPCEMU_TIMER3=1
VPCEMU_ADC1=812 VPCEMU_PAPER=present VPCEMU_SENSOR=1 VPCEMU_DVP=1 VPCEMU_TE_MS=16.7`.)

The page runs the first program of its list (`PROGRAMS` in [web/app.js](web/app.js)); the menu in the bar or `?prog=NAME` chooses another. In the programs that print, the paper comes out above the camera, with "Tear off" and "Save PNG":

    ./serve.py                             # then open http://127.0.0.1:8642/   (--port N for another port; Ctrl-C stops it)

The server binds to 127.0.0.1 only, sends `.wasm` as `application/wasm`, disables caching, and **reloads the page by itself when
any file under `web/` changes** (also after `./build-web.sh`): `/__reload` is a server-sent event stream giving a fingerprint of the
tree, and the page reloads when it changes. The hardware reference is at `/hardware/` when the Python that runs the server has `../docs/web/requirements.txt`, made again and
reloaded when a file of `docs/` changes. The page also works from any other static server (without the reload).

If `web/assets/` is empty, the page says so and asks for `./copy-assets.sh`.

A program can have a memory card on the page: `card` in its entry of `PROGRAMS` lists the files on it, path on the card first, then the
file in `assets/` (which `copy-assets.sh` must copy there):

    card: { "APPS/hello.elf": "hello.elf" }

The page fetches them, and [card.rs](wasm/src/card.rs) makes the card in memory with our own [fat](../rust-sdk/fat) library: FAT16, 72 MiB
more than the files take. It is the card of `--sd` (**invented**, above). It is made anew at each start: what a program writes to it is
lost at "Restart". A program without `card` has no card; if one of the files cannot be fetched, the program starts without the card, and the log says so.

### Publishing

The page is at https://code.jonathanperret.net/vision-print-cam/. `.github/workflows/pages.yml` republishes it on every push to main (and
on demand, `gh workflow run pages.yml`) with GitHub's Pages actions: it builds `vpc.wasm` and the programs
(those `copy-assets.sh` names; the page also has them to download), on macOS, and takes the rest from this repository: the page files, the stock firmware dump and `web/camera.png`. A program that does not build stops it. `assemble-site.sh` lists the files.
The hardware reference is published with it, at https://code.jonathanperret.net/vision-print-cam/hardware/: `../docs/web/build.py` makes its pages from `docs/hardware/`, and
a link there that leads nowhere stops the publishing.

### Keys

| Keyboard | Camera key |
|---|---|
| Up, W | UP |
| Down, S | DOWN |
| Left, A | BACK |
| Right, D | M |
| Space, Ctrl | SHUTTER |
| Return, E | PRINT |
| Esc, P, Tab | POWER (held 1 s: most programs switch off; the emulator stops, "Restart" starts again) |

A program can have its own mapping (`keyboard` in its entry of `PROGRAMS`) and its own notes on the page.

The same keys are on the page as buttons placed as on the camera (UP, DOWN, POWER left of the screen; BACK, M, PRINT right of it;
SHUTTER on top), for mouse and touch. One key at a time: the key pressed last wins. Sound starts at the first
key press or click (browsers demand a user gesture); the "Sound" button mutes. The line under the screen shows frames per emulated
second, emulated speed against the wall clock, the CPU clock and the time one screen refresh spends emulating.

Pacing: each animation frame runs the emulated time the wall clock has advanced, at most 50 ms; beyond that (slow machine, hidden
tab) emulated time is dropped rather than caught up. A longer limit would make the keys less responsive when the host is slow.

## What is checked

`cargo test -p vpc-core` (also part of `cargo vpc test`, on GitHub): the caches, the keys, the watchdog, the refused writes, what a peripheral needs before it works
([wiring_tests.rs](core/src/wiring_tests.rs): clocks and pins of the flash, the card, the screen, the UART, the PMIC, the ADC, the sound; the PSRAM's start; the copy
channels; the overflow bit, the CPU's stops, the end of the on-chip RAM, registers 1 and 3; timers 1 to 3 read without interrupts, an interrupt without bit 14; a sector written to the card; what the watchdog reads; the free-running counter; the TE event and its first wait; the sensor's and the capture's rules; the I2C's pins; a buffer off its multiple; a refused program file's broken rule; the alarm read back; the panel at a launch and at power-on, frames nobody sees and why, PE2 low at a frame, the panel's two resets; one command to a selection of the PMIC; the UART's and the sound's rates by clock, divider and code; the sizes of the reference's landscape picture in the panel's order; a card transfer with bit 1 of its control set; that the log calls no register unmodelled that has a model: the copy channels, the rotation engine, 0x88e4, 0x8884, the PSRAM's three; an input with nothing on it following its pulls; interrupts and exceptions at base 0 and at another base, and the line for an empty slot; a write to the JPEG's 0xc0a4 other than 8 and 320 said), and the start through the BootROM
([bootrom_tests.rs](core/src/bootrom_tests.rs)): a valid flash, an invalid one with a card and without, a header's code that reads from its own sector in a partition, the factory words, a program that does not secure the supplies, the restart by the watchdog, the ROM's own flash commands left unreported, the least header of the reference and each reason for passing one over, what the stock firmware leaves of the panel, the hidden KiB (loads give
zeros, the two `l.rfe`, the camera's runs come out the same).

The rest is by hand, for work on the emulator that should change nothing, such as making it faster:

- `tools/check-equivalence.sh OUTDIR` runs one scripted session ([tools/session.sh](tools/session.sh), 17 emulated seconds of `doom.elf`; ten screenshots; WAV) in the
  native build and the wasm build under node, and compares the native run with a recording, [tools/session.ref](tools/session.ref) (the script says how to record it again).
- `node tools/program-check.mjs`: programs in wasm, with no browser.
- `node tools/browser-check.mjs OUTDIR`: the page in headless Chrome, with a throw-away profile; screenshots in `OUTDIR`. It waits in emulated seconds, so a slow
  machine does not fail it.

## What is not checked

- Touch input (the buttons use pointer events; only a mouse press is simulated), drag and drop (only the file input), Safari and
  Firefox, phones, a server other than `serve.py`.
- Sound quality in the page: the worklet resamples 16 kHz by linear interpolation and keeps 60 to 250 ms queued; when the page
  runs below 100 % speed the sound must break up.
- Speed on a slower machine. There is no frame skipping and no shortcut for idle loops: every instruction is interpreted (`--skip` leaves out what the option says, no more).
- What is listed as unverified below.
- **What a program does that the emulator is indifferent to**, so a run here says nothing of it: the dividers of the I2C, the card and the flash (any value works, at once); the UART's receiving (nothing ever
  arrives); the timers' PWM outputs (no pin moves); the change of the CPU's clock (taken at once, with the PSRAM answering all the while: whether its instructions lie in one block of the cache is not judged); the card's
  events register 0x9884, which the reference has written whole (a program that reads it, changes bits and writes it back passes too); the order and the number of the writes that make a volume (codec registers 2, 3, 4
  and the amplifier byte: the level changes nothing in the sound here, only the amplifier byte at 0 silences it); a pull on any pin but those named under "Pins" below; the JPEG peripheral's registers
  0xc0a8, 0xc0ac and 0xc0b4 to 0xc0bc, which take any write without a word (the reference gives nothing to write there, so nothing is expected: a program that strays there, as one that writes its 40 filter words
  past their place does, is told only at 0xc0a4, where the reference has 8, then 320, and anything else gives one line of the log).

## What is modelled, and where each fact comes from

- **CPU** ([cpu.rs](core/src/cpu.rs)): OpenRISC ORBIS32, little endian, no delay slots, `l.jal`/`l.jalr` link PC+4 (docs/TOOLCHAIN.md
  and SOC_IDENTIFICATION.md of the reference project; the BootROM disassembly has no slot instructions either). All instructions that
  occur in `doom.disasm` and the first screen test's disassembly, plus `l.cmov`, `l.ff1`, `l.ext*`, `l.rfe`, `l.addc`, the multiply-accumulate
  ones, `l.lwa` and `l.swa`. Odd cases do what the camera did when tried ([re/cpu.md](../re/cpu.md)): an unaligned load or store is
  **skipped** (and logged), and so are `l.sys`, `l.trap` and unknown instructions; `l.adrp` raises the illegal-instruction exception; a division by
  zero gives 0.
  The overflow bit (SPR 0x18 bit 11) is set by a signed overflow in an add, a subtract or a multiply and by a division by zero, as **measured**; that
  each of those clears it otherwise is **inferred** (the OpenRISC manual). SPR 0x18 reads and writes the three flags (compare 9, carry 10, overflow 11). A load from where there
  is nothing, or a jump to an unaligned address, **stops the CPU**, as on the camera, where only its watchdog ends that: the emulator ends the run
  ("the CPU stopped"). **Inferred** to do the same: a store to where there is nothing, a jump to where there is nothing.
  A read of register 1 or 3 gives `65803200` and vector 0x20 at the next instruction, as **measured** (the traces of `0x100344` in `re/bootrom-hidden/history.jsonl`); 0 and 2, which
  read the same number, are **inferred** to do the same. This is not so for every number without a register: `0x0300` and `0x1c00` were read on the camera with no fault. So any
  other number the emulator does not know is storage, and the log names its first read and write.
- **What the caches hold** ([cache.rs](core/src/cache.rs)): an option, `--cache-contents` or `VPCEMU_CACHE_CONTENTS=1` (`tools/checks.sh` uses it for the suites that test transfers and the starting of programs; a run takes
  about 1.4 times as long; the time inside the emulator does not change, and the web page does without). Old instructions go on running until the cache is
  emptied, stores wait in the data cache, and a DMA sees the RAM. The log says `OLD CODE`, `OLD DATA` or `NOT WRITTEN BACK` where that matters.
  `--after-stock T` launches the program from the stock firmware's RAM and caches, T seconds after its power-on. Measured: sizes, a store loads its
  line, how the instruction cache is emptied. **Inferred**: the way not used last is replaced; the on-chip RAM is not cached (the stock routines skip it);
  `0x180c` leaves its lines; `0x1814` writes back, then invalidates (re/cpu.md); `0x1804`, which nothing calls, invalidates; `0x2008` with the cache on does nothing;
  a reset empties both; the loader's stores go through the data cache, and all have reached the RAM at the jump, since `tools/ramlaunch.py` reads
  everything back and 8 KB more. It gives the camera's results of 2026-12-24: builds from before the fix run old code from the stock firmware, also with
  the data cache or the interrupts seen to, and not once the instruction cache is emptied.
- **Exceptions and interrupts**: 16-byte slots at the base in SPR 0x50 + the vector's number, with bit 14 of SPR 0x18 set. Base 0 is what the camera was seen with; any other base is **inferred** (the register is the OpenRISC manual's for
  this, and nothing on the camera used one: [the open question](../docs/hardware/open-questions.md#cpu-memory-start)). An interrupt delivered to a slot that holds no code, 16 zero bytes in the RAM or no memory there, gives one line of the log,
  `interrupt for vector 50, base ... (SPR CPU_VBASE (0050)): the slot at ... holds no code`, and the CPU goes there all the same; an exception to such a slot ends the run. The exceptions: 0x20 after a read of registers 0 to 3, 0x70 illegal
  instruction, SPR 0x40 holding the illegal instruction's own address, or that of the instruction after the read. A fault with no handler installed stops the emulator. Interrupts are
  delivered to a program in RAM as soon as it lets them in (bits 1 or 2 of SPR 0x18, and its lines in 0x4800; without bit 14 the run ends at the first one): `VPCEMU_IRQ` above has the model and its variants.
- **Memory**: the PSRAM, 0x02000000 + 4 MiB, once started (the table above); on-chip RAM 0..0x4fff, 20 KiB as **measured** (`re/cpu.md`); the USB controller's
  packets at 0x8000..0x8fff, plain memory. The rest of the first 64 KiB holds nothing: a store there is lost (seen at 0x5000 on the camera) and the log says so,
  a load gives 0 (**invented**: what it gives on the camera is not known). BootROM 0x100000 + 64 KiB from `dumps/bootrom.bin`, read
  and executed ("Power-on" above). Anywhere else the CPU stops (above).
- **Launch state** ([launch.rs](core/src/launch.rs)): the program's pieces put in RAM and the rest of them cleared, everything else left as noise. A file without our
  note, for another board or with a wrong checksum is refused, without an option to load it anyway (`--ram` and `--entry` start anything, in the same state:
  registers, clock, calibration word);
  entry with r3 = 0x02000000 and r9 = 0x102564 as the BootROM's 0xCB helper at 0x102530 does, r1 just
  below the loader's stack 0x4f6c. Registers start with the values the first screen test (removed since) read from the real camera in loader mode
  (logs/lcdprobe-20261220-165202.json, "before"), the PMIC likewise, plus the 96 MHz PLL pair and timer set-up that changing the clock
  relies on. Not in that log, and set as the stock boot leaves them in this emulator: where the flash, the card and the UART are and that they are on
  (0x8344, 0x8340, 0x8100, 0x9080, 0x9280, 0x9000), 0x8880, 0x8884, and the sound's filter. The UART's output has no pin then: the stock firmware takes PA7 back
  for its light 0.9 s after power-on. RAM outside the windows is filled with pseudo-random bytes (on the camera it holds old data).
- **Time**, measured on the camera on 2026-12-23 ([re/cpu.md](../re/cpu.md)): multiply and divide 16 cycles; a load or store 1, after which the memory
  stays busy (3 cycles from the start of the access, on-chip RAM 2) and only the next access, or a reader of the loaded value, waits; a data and a code cache of
  8 KB each (2 ways, 16-byte lines), a miss 38 or 39 cycles more, 23 more again when the line replaced had been written to. Run by `cputests`, this gives the
  camera's figures within 6 %. Always as if both caches were on. Not modelled: DMA slowing the CPU (3 % at most while a frame goes out).
  **Timers 1 to 3** (0x9810..0x983c, status 0x98ac..0x98b4) count for every program, whether it reads them or takes their interrupts: bit 0 of the control runs one, bits 13:11 divide the
  CPU's clock, the count starts again after the period and the line is then pending until bit 5 of the status is written (read from the stock firmware's set-up and handlers; the
  cycle counts **measured** with timer 3). The clock choice of bits 10:8 is not looked at for them (only timer 0 is known to count the oscillator), and the compare register and the PWM outputs do nothing.
  Otherwise one cycle per instruction, three more for a taken branch or jump. That reproduces both figures [clock.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/clock.md) gives for
  its calibration loop (2390 ticks at 96 MHz, 1593 at 144 MHz) exactly. The CPU frequency follows the PLL1 coefficient (SPR
  0x885c / 2). SPR 0x9804 is the 14-bit 32768 Hz counter. The DOOM image reports 35.0 frames per second, as on the camera.
- **Screen** ([panel.rs](core/src/panel.rs), LCD part of [soc.rs](core/src/soc.rs)): bytes through SPR 0xa858 with the command/data
  line on PE2; frames through the compositor ([compositor.rs](core/src/compositor.rs): trigger a800 bit 1, completion a804 bit 3
  and c80c bit 0) converted with full-range BT.601 to RGB565 and fed to the panel. Panel: 2a/2b/2c/3c, 36, 20/21, 3a (16 and 18 bit),
  10/11, 28/29, 34/35, the software reset `01`, the reset line (SPR 0x8874 bit 8) and the backlight (PMIC register 0x54 bit 6): the picture is black unless the panel
  is awake, on and lit. The light goes dark as soon as its bit is cleared: the real one shines on for some 10 ms (**not modelled**, so dimming by switching looks deeper here than it is). `01` leaves the panel as the reset line does (**inferred** from the MIPI DCS standard; not tried on the camera); the log names the two apart, `panel: software reset (command 01)`
  at its first use and `panel: hardware reset (the reset line)` with `-v`. **When frames arrive and nothing can be seen**, the log says once, half a second after the first such frame, which of
  these holds: the panel is asleep, the display is off, the backlight is dark (not at once: a program rightly sends its first picture before it lights the screen). A frame started with the data
  line PE2 low is logged as `frame sent as commands: PE2 is low`: the panel takes its bytes for commands (which commands they make, and what the camera's panel does with them, is **not modelled** beyond the commands above). Its memory keeps the picture over a reset (**assumed**: the camera showed flashes of the last program's picture, 2026-12-24)
  and starts as magenta and green stripes; the log says so when the panel is lit with pixels not written since the reset, and when it is reset
  with the backlight on. The view is the owner's: panel origin top right, 240 axis down, 320 axis right to left.
  The panel's pins: PE3 gives the TE pulses (period measured, or that of `--te-ms`; 1.1 ms high, the datasheet's 1.0 to 1.3) while they are on and the panel is awake. With pin mux 16 at 0
  a program can drive the bus itself: a byte on PC5..12 is taken when PE1 rises while PE4 is low, PE2 telling commands from data. The panel answers no read, as on the camera.
  Which commands the panel needs: out of sleep (11) and on (29) for a picture, 3a for the pixels' format (18 bits after a reset), 35 for the TE pulses. The maker's
  set-up, the first 25 commands of the stock table, does nothing here: what the camera's panel shows without it after a reset is **not known**, so the picture is the same,
  and the log says when a panel is switched on without any of it. A program launched into RAM finds the panel set up, awake and on, and the backlight dark ("Run" above; `--panel-reset` for a panel not set up).
- **Keys**: ADC channel 3 converts the ladder's value, 1023 with no key; see `--ladder` and the ADC's lines in the table above.
- **PMIC** (SPRs 0x88e0/0x88ec: its registers, and the clock and memory the stock firmware keeps there; **at power-on** 0x40 = 02 and 0x44 = 10, as a power-off leaves them, and the others what a running camera read less the bits the stock firmware sets at its start (0x42 = 50, 0x54 = 01, 0x58 = 04, 0x5a = 00): 04 in 0x58 was read on another camera with this chip before its start set bit 3 ([research/silvergear/power-ddr.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/silvergear/power-ddr.md)), the rest is **inferred**, and 5a read 09 there before and after, so its 00 here is **invented**; **one command to a selection**: a register's read or write is two bytes, and bytes that follow
  them before bit 8 of 0x88e0 is cleared are ignored, with one line of the log, `PMIC: bytes after a finished command in one selection are ignored: deselect between commands`. What the camera's chip does
  with such bytes is **not known**: every transfer seen to work there had one command, so ignoring them is **invented**; its alarm, command 51 (command 50 reads it back, **inferred**: the stock firmware never reads it), raises bit 1 of 0x88e0 when the count reaches it with bits 21 of register 58 set, **invented**), **watchdog** (0x880c; a write of 0x39 stops the
  emulator as a reset, and so does going unfed for 0.112, 0.449, 1.80, 7.19 or 28.7 s with time 3, 4, 5, 6 or 7, checked every millisecond; `--no-watchdog`
  turns that off. The periods were measured on another camera with this SoC, [research/watchdog-power.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/watchdog-power.md)), **UART** transmit (a byte is sent when the UART is on, bit 4 of 0x9080;
  it leaves the chip when the output is on PA7: pin mux 2 = 6 and PA7 the UART's in 0x8100; `--uart-pin` above. The status register always says "the byte is sent". **The rate** is the CPU's clock / (divider 0x9084 + 1),
  as the reference has it (the divider **read** in the stock firmware, 1249 at 144 MHz; that it counts the CPU's clock at other frequencies is **inferred**): the log gives it at the first byte and after each change of the clock or the
  divider, and warns when it is more than 3 % from 115200, the one rate the text is taken to be read at. The text is shown whatever the rate, never garbled: a warning is all a wrong divider gets), **SPI
  flash** (JEDEC 5e4015, read, status; program and erase only change a copy in memory), **audio DAC** (blocks by DMA with the one-deep
  queue; **the rate** is the reference's table for the code in the codec's register 0 (0 48000, 1 44100, 2 32000, 4 24000, 5 22050, 6 16000, 8 12000, 9 11025, 10 8000) times the CPU's clock / 144 MHz,
  so two thirds of it at 96 MHz: **measured** on other cameras for codes 2, 6, 10 at 144 MHz and 0, 4, 6, 8 at 96 MHz, **inferred** for the other codes and clocks; a code not in the table is logged and played as code 6.
  The log gives the rate when playing starts, and says when a change of the code or of the clock changes it while a block plays: the rest of the block then goes at the new rate (**invented**: not tried on a camera); silence while the filter's 27 coefficients are all 0, **inferred**: a filter of zeros gives zeros; and while the amplifier is off, the low byte of 0x8874, **inferred**
  from the stock firmware setting `bb` there to play; a start from the flash finds the coefficients at 0, **invented**, a launch into RAM those of the stock firmware), the
  **microphone** ([mic.rs](core/src/mic.rs): a triangle wave of 500 Hz written to the blocks given, **invented**; bit 2 of 0x9114 says "ready" after bit 31, not "full":
  a block fills only while bit 0 of 0x9100 records).
- **Clocks and pins** ([wiring.rs](core/src/wiring.rs)): a peripheral does nothing while its clock gate is closed (0x8840, 0x8844; 1 stops its clock), and the log says once which peripheral and which bit:
  the flash SPI (0x8840 bit 20 and 0x8844 bit 3: no transfer ends), the bus to the PMIC (17), the ADC (29: no conversion), the card's controller (22), the sound (24 and 30:
  nothing plays, nothing is recorded), the screen controller (25) and the compositor (7: no byte, no frame), the JPEG peripheral (31), the sensor input (27), timers 1 to 3 (11 to 13),
  the USB controller (0x8844 bit 0), the run-length encoder at 0xd000 (bit 1), the rotation engine (bit 2). The bits are read from the stock firmware; that they are clock gates, and that a peripheral does
  nothing while its bit is set, is **inferred**, never tried on the camera ([why](../docs/hardware/soc/clocks-power.md#clock-gates), and [the tests that would tell](../docs/hardware/open-questions.md#clocks-power)):
  all of this behaviour rests on it. The registers of a stopped peripheral still keep what is written, so a program that sets a peripheral up and opens its clock gate afterwards
  passes here; the camera may not allow it. **Not judged**: timer 0, which is the time of every program (no code of ours or of the stock firmware opens its clock gate, 10, which is open
  whenever they run); the DMA copy channels, whose clock gate is not known; the resets of 0x8880 (the stock firmware runs the rotation engine without ever setting its bit there, so either the
  register is not 0 at power-on or a 0 does not hold the peripheral; the JPEG peripheral used with its bit, 2, clear works, and the log says so once); the second JPEG peripheral (not modelled).
  The BootROM reads the flash, and the bootstrap talks to the PMIC, without opening a clock gate: started from the flash with those clocks stopped (`--spr 8840=...`), nothing starts.
  **Pins**: the flash answers when pin mux 5 is 1 (0x8344 bits 21:20) and PA8, PA10, PA11 are the peripheral's in 0x8100, else transfers end and read `ff`; the card when pin mux 7 is
  set (bit 16) and PA0..PA2 are; the screen gets bytes and frames when pin mux 16 is 13 (0x8348 bits 9:6) and PC5..12, PE1, PE4 are (a frame still takes its time); the first I2C reaches the sensors when its pin mux is 3 (0x8348 bits 2:0) and PD13, PD15 are the peripheral's (0x810c), else no byte is acknowledged and `ff` is read; the UART and
  the sensor input as said above. The pin mux numbers are read from the stock firmware's table, the screen's tried on the camera; that a pin not marked in 0x8100 does not reach its peripheral
  is **inferred** from every set-up that works marking it. **Pulls**: the pins that the board's
  table of the reference has no line for (PA4; PB3; PC0 to PC4, PC13 to PC15; PE0, PE5 to PE9, PE12
  to PE14) have nothing on them here, and so have the
  screen's data pins PC5 to PC12, which the panel never drives: one of them that is an input (and,
  but for the screen's, the program's own in 0x8100) reads 1 with its pull-up on and 0 with its
  pull-down on (measured on the camera for PA4 and PB3, **inferred** for the others); PA5, PA12 to
  PA15, PB2, PB4 and PB7 to PB15 read 0 as inputs, as there; with neither pull, or both, it reads
  what was last written to its level (**invented**). The forces (0x81c0, 0x8200) change nothing, as
  on the camera. Every other pin reads as before, whatever its pulls: the level written, or what its
  model gives (the paper sensor on PA7, the TE line on PE3). **Not judged**: a pin's direction, but
  for the sensor's data (the BootROM reads the flash with PA8 as an input, the
  stock firmware with PA8 as an output); the "in use" registers (0x8380); the fixed values of the
  flash's set-up other than these (0x8850 bits 31:28,
  which the BootROM has at 1 and the stock firmware at 3, the control word 0x9000, 0x924c..); 0x9280 bit 12 for the card.
- **Said, not refused**, because what the camera does is not known and a refusal would be invented: a buffer off the multiple the reference gives for its peripheral (32 bytes for the
  compositor's planes, the JPEG encoder's planes and output and the loudspeaker's block, 16 for a sector of the card: only such multiples were tried on the camera; the rotation
  engine alone refuses, 64 and 32); the PSRAM started without its delays having been looked at (0xf818 never read; the chip's answers there are not modelled, it reads 0);
  the JPEG peripheral used with its reset bit clear; a program of the flash or the card that has not told the PMIC to keep the camera on (06 in its register 40) one second
  after power-on, where a camera turns off once POWER is let go. Each gives one line of the log, and the run goes on.
- **The UART's text** is shown a line at a time, when its end of line comes or 255 bytes are there; `vpcemu` shows an unfinished last line when the run ends.
- **Without effect here**, their effect on the camera being unknown or not modelled: the bits of the microphone's analog stage (0x886c: the microphone gives its invented wave
  without them); the set-up of PE3, the TE line's pin (the event comes whatever the pin's direction and pulls); a JPEG file of 4:4:4 is decoded wrongly (the peripheral is always
  given 2 as the first component's horizontal sampling by the stock firmware; the log says when it is given something else).
- **Refused writes** ([guard.rs](core/src/guard.rs)): a program that would damage the camera is stopped, and the write is not carried out: the
  strobe PA9 or a motor phase raised without the supply PB6, PB6 switched on while PA9 is high, any of them pulled up or forced high, PE15
  changed, PA9 high for more than 1 ms, PB6 on for more than 20 s, the SPI flash erased or programmed. Only changes are judged, and
  switching off never is; the stock firmware is not judged, and the settings of our camera application (`0x1fa000..0x1fc000`) may be written. `--no-guard` turns this off, `--allow-flash-writes` the flash rule alone;
  `--long-print` lets PB6 stay on for a print longer than a page (`apx`'s `print-rows`), but not for more than 3 s without a pulse. It does
  not know source files: which one may write which register stays with the programs' own checks. The limits are ours, not the hardware's.
- **Stubbed**: without `--usb`, USB reads as "no host" (no bus reset, no interrupts; the PHY reports ready; no APXD). Without `--sd`, a card that
  never answers (our programs say that there is none); the card of `--sd` is described above. Pins that no model reads, cache control, compositor coefficients, the codec's registers but the
  filter and the rate: plain storage (`-vv` logs the first access to each). Accepted without a check, because what the camera does without them is not known: the 40 filter words of
  the JPEG peripheral and the 24 of the sensor input's scaler (the log says when they are all 0), the steps of the USB transceiver's start (0x9840 and the rest are stored; two orders are
  known to work, the BootROM's and the stock firmware's). Not modelled at all: the timers' PWM outputs, the second JPEG peripheral (0xb800), the second I2C, the registers at 0x92a4..,
  the reading of the chip's factory words by a program (the port answers the ROM, above). Battery ADC channels 9 and 11 return 600 and 246; every start in RAM (a program's file, or `--ram` with `--entry`) finds the BootROM's copies of the
  factory words at on-chip 0x4fa4 to 0x4fac (`5e0651f1`, `43`, `ce000000`: those of the one camera read), 804 as the calibration word at 0x1fec, which is what the stock bootstrap writes for that factory word, and a clock set to 2026-12-24 12:00 (**invented**). Sensors, printer, capture: only the bench models
  above, when asked for. Any other register is logged once with the PC and behaves as storage.
- **Compositor, logged once and left out**: the scaler off (bit 7 of c818; done as if on), a background with a place (bit 4), bits 11 and 12 (light blue a little
  bluer on the camera), the colour adjustment (bit 13 with c838 other than `0x4000`), gamma tables, the matrix, other output formats, options of c85c but the
  one that hides, order 6 (coloured bars on the camera; black here), a picture at a negative place. After an error the window is left as it was here; on
  the camera it comes out in one light colour. That c81c is not 0 at power-on is **inferred**: with 0 the colours are gone, and the stock firmware shows
  colours without writing it. The colours' stream for sizes that do not match, and a linear mix for the opacity, are inferred too. Sending does not
  slow the CPU's memory accesses here; on the camera order 4 does, by 40%.
- **Unverified**: frame
  transfer time for other sizes than the whole screen's 11.8 ms, measured (one LCD clock per byte); the compositor's YUV arithmetic; MADCTL beyond 0x00
  and 0xa0; the panel's state at a launch into RAM, but for the backlight (inferred, above); r4/r5 at entry; the watchdog's periods on this camera, and times 0 to 3,
  which were never timed and do not expire here; what survives a watchdog reset (the emulator stops, or restarts with `--restart`).

**Credits.** What many registers do was first worked out by matu6968: their [appotech-sdk](https://github.com/matu6968/appotech-sdk) and its research notes ([README](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/README.md)), MIT licence. The models here
are ours, written from those and from this camera's firmware.

What was tried and measured, with dates and builds: [history](../docs/history/emu.md).
