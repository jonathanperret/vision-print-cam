# emu: the camera emulator in Rust, native and in a web page

The emulator of the Vision Print Camera 211646 (AppoTech JT5295). It runs our RAM images unmodified: DOOM and the Rust programs,
with bench models for what those touch, including a thermal head that draws
the printed paper. One core crate serves two front ends: a headless command line used for checking, and a WebAssembly build shown by a
small static page. Nothing here talks to USB or to the real camera.

The folder was `emu-rs/` and the program `vpcemu-rs` until 2026-12-23. It began as a port of a C emulator (then also `emu/`, `vpcemu`) and of the experiments' copies of it (`*/emu-copy/`); those were retired and
removed on 2026-12-21, once this one did everything they did with the same results (see "What is checked"). They are in the Git
history (last in commit `0b270b0`). The C emulator's SDL window was not ported: the page replaces it.

State on 2026-12-20: the native build and the wasm build give the same pictures, sound and machine state as the C emulator on a
scripted session. The page was only run in headless Chrome: **nobody has looked at the live page, played it or heard its sound yet.**

## Layout

| Path | What |
|---|---|
| [core/](core/src/lib.rs) | `vpc-core`: CPU ([cpu.rs](core/src/cpu.rs)), SoC registers and peripherals ([soc.rs](core/src/soc.rs)), panel ([panel.rs](core/src/panel.rs)), RAM launch ([launch.rs](core/src/launch.rs)), the experiments' bench models and the paper ([lab.rs](core/src/lab.rs)), the BootROM's hidden first KiB ([hidden.rs](core/src/hidden.rs), made by [tools/hidden_rom.py](tools/hidden_rom.py)), the power-on and the stock firmware ([stock.rs](core/src/stock.rs), its JPEG decoder [jpeg.rs](core/src/jpeg.rs)). `no_std` + `alloc`, no dependencies, no platform code: log lines, UART lines and audio samples leave through the `Host` trait |
| [cli/](cli/src/main.rs) | `vpcemu`: headless command line with the C emulator's scripted options, the bench models; its own small PNG writer ([png.rs](cli/src/png.rs)) |
| [wasm/](wasm/src/lib.rs) | `vpc-wasm`: the core behind about thirty plain C-ABI exports, and the page's memory card ([card.rs](wasm/src/card.rs)). No wasm-bindgen, no imports |
| [web/](web/index.html) | The page: [index.html](web/index.html), [style.css](web/style.css), [app.js](web/app.js) (screen, keys, pacing, fetching the image), [vpc.js](web/vpc.js) (glue to the module, shared with the node check), [audio-worklet.js](web/audio-worklet.js). No framework, no bundler. `web/vpc.wasm` and `web/assets/` are build products and git-ignored |
| [build-web.sh](build-web.sh) | Builds `web/vpc.wasm` |
| [copy-assets.sh](copy-assets.sh) | Copies the programs the page offers (their committed `.elf` files), the files for their memory cards, the flash dump and the BootROM into `web/assets/` |
| [serve.py](serve.py) | Local server on 127.0.0.1 with auto-reload |
| [tools/](tools/check-equivalence.sh) | [scramble.py](tools/scramble.py) (a flash or card image, scrambled as the BootROM reads it). The checks: [session.sh](tools/session.sh) (the scripted session), [run-session.sh](tools/run-session.sh), [compare.py](tools/compare.py), [session.ref](tools/session.ref) (its recording), [node-run.mjs](tools/node-run.mjs), [check-equivalence.sh](tools/check-equivalence.sh), [program-check.mjs](tools/program-check.mjs), [browser-check.mjs](tools/browser-check.mjs) |
| [shots-stock/](shots-stock) | Screenshots of the stock firmware |

The flash dump and the BootROM (`../dumps/`) are what the camera boots from when no program is given. Programs need neither: without them
the BootROM area reads zero, a jump into it stops the emulator, and the flash reads `ff`.

## Build

Needs Rust (1.100 here) and, for the page, the `wasm32-unknown-unknown` target (`rustup target add wasm32-unknown-unknown`).
No crates are downloaded: the workspace has no dependencies outside itself.

    cargo build --release -p vpcemu     # native: emu/target/release/vpcemu
    ./build-web.sh                         # wasm: emu/web/vpc.wasm (about 440 KiB)
    ./copy-assets.sh                       # the programs and dumps into emu/web/assets/

(all three from `emu/`). The programs themselves are not built here.

## Run

The emulator starts the camera with what it is given: the contents of the flash, of the RAM, and an entry point. A program's `.elf` file
gives the last two. Nothing in the emulator is particular to one program.

    python3 tools/mkfat32.py /tmp/card.img APPS/doom.wad=../doom/image/doom.wad
    target/release/vpcemu ../doom/image/doom.elf --sd /tmp/card.img --seconds 9 --shot 6:/tmp/title.png --key 6.5:PRINT:0.2 --shot 8:/tmp/menu.png
    target/release/vpcemu --seconds 6 --shot 5:/tmp/menu.png        # switched on: the BootROM boots the flash, here the stock firmware

| Option | What |
|---|---|
| `FILE.elf` | RAM contents and entry point of a program (whatever the file's name), started in the state the BootROM's USB mode leaves. A damaged file, or one for another camera, is refused |
| `--ram ADDR:FILE` | More initial RAM contents, address in hex (repeatable) |
| `--entry ADDR` | Where to start (default: the program's) |
| `--flash FILE` | Contents of the flash (default `dumps/stock-flash.bin`; the file is never written) |
| `--ram-at T:ADDR:FILE` | Put a file in RAM while the program runs, as over the USB debug link |

Without a program or `--entry` the camera is switched on (next section). Times are emulated seconds; the program's UART console and the emulator's log go
to stderr. Other options: `--seconds N`, `--key T:NAME:D`, `--shot T:FILE.png`, `--shot-every S:PREFIX`, `--wav FILE`, `--scale N`,
`--no-flash` (an erased flash), `--ram-zero` (RAM starts at zero instead of noise), `-v`, `-vv`, `--bootrom FILE`,
`--no-bootrom`, `--root DIR` (the project folder, otherwise found from the program's path), `--trace` (after each screenshot: cycle
count, PC, hashes of picture, RAM and registers) and `--dump ADDR:LEN:FILE` (memory at the end, hex). `vpcemu` alone lists them.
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

The CPU starts at its reset address and runs the BootROM (`dumps/bootrom.bin`; `--bootrom` for another file), its hidden first KiB included. The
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
| `0x9940..0x9948`, a port from which the ROM reads three words, the first of them its key | the exchange is read in the ROM; that the words come at once and are 0 is **invented** (`--spr 9940=V` gives another) |
| `0x9268`, `0x9264`, bit 5 of `0x9000`: the flash's key | with the bit set, what comes in from the flash is XORed with a shift register, as **measured on the camera** ([how](../re/bootrom-hidden.md), "What the flash key does"). Whether what is sent to the flash changes too was not tried: here it does not (**invented**). The stock flash does not use the key |
| A program stored scrambled (header flag bit 7; images made by [tools/scramble.py](tools/scramble.py)) | how the ROM makes the key and when it sets it: **read in the ROM** ([how](../re/bootrom-hidden.md), "How a scrambled program starts"). It starts from the flash because the word at `0x10017c` is `l.andi r4,r4,3`, **seen on the camera**; the tests also run the word first listed, with which it does not. A scrambled start itself was **not tried on a camera** |
| The key and the card | the ROM sets the key around the card's reads too, but the card's data does not go through it: **measured on the camera** (`re/bootrom-hidden/cardkey.py`) |
| The flash on other pins (`0x8344` bits 21:20 = 2) | nothing there: `ff`. **Inferred** from the ROM's tables |

A program launched into RAM can call the BootROM too, and gets the same instructions, but for the USB loader's entry and the place it was launched from: those two
stop the emulator, as before. Started again that way through `0x100300`, the camera lacks the models of a power-on; the log says so.

### Stock firmware

Without other options that is what the flash holds: `dumps/stock-flash.bin` (`--flash`/`--root` say where
it is), and the emulator runs the camera's own firmware: boot logo, **main menu with its six icons, keys moving the selection, the live
viewfinder** in the photo and video pages, the Play Back, Settings, Game and Music pages. What each part rests on is in the header of [core/src/stock.rs](core/src/stock.rs); in short:

| Part | Basis |
|---|---|
| CPU, SPI boot, timers, PM chip, ADC key ladder, UART, DMA channels 0x8900, rotation engine 0x898c (its result and time measured on the camera, for every program; docs/hardware/soc/copy.md) | read from the stock code that drives them (addresses in the comments) |
| ADC (`0x9170`..`0x9178`): a conversion takes 11.5 us, 3.9 when it is started as soon as the one before has ended; busy (bit 6) at once and until then; the result is the old one meanwhile; bits 13 to 31 read 0; with bit 12, the channel of bits 11:8 at the end | **measured** (2026-12-25): the driver's reading 25.2 us, 13.9 of them its own wait, which the emulator gets by running it; 1000 readings in a row 4.0 us each; the same with dividers 71 and 127. Which conversions are short, and "as soon as" (within 1 us), are **inferred** from three timings: nobody has looked further |
| ... its ten bits are decided one after the other during the conversion, against the input of that moment | **inferred** from the odd readings recorded as a key changed: 896, 960, 511, 767 ([settling.csv](../re/keys/settling.csv)); `cargo test -p vpc-core readings_during`. The moment of each bit is **invented** |
| ... no interrupt, no free running (bits 5 and 8 are plain storage), and no settling of the input after a change of channel (the camera reads 729 to 1023 with no wait at all, right with a short one) | none found on the camera; the last is **not modelled** |
| Interrupt line 12 is always pending, whatever the ADC does; `0x480c` shows it when bit 12 of `0x4800` lets it through | **measured** in our programs (2026-12-25); in stock mode **inferred**. Lines 5 and 6 were pending too then: not modelled |
| Interrupts: line n on vector 0x50 when bit n of 0x4804 is 0, else on 0x80; 0x480c = 0 when nothing is pending | read on the camera (irqtests, 2026-12-23) |
| Interrupt entry in stock mode: only the vector's own enable bit is cleared, 0x80 goes first and interrupts a handler of 0x50, not the reverse; 0x480c bits 24..26 show what is served | measured on the camera (irqtests, 2026-12-23); still delivered at millisecond boundaries only (**invented**) |
| Panel tearing-effect period 624/32768 s (19.04 ms) | measured on the real camera (AGENTS.md, preview-te); longer than the 11.8 ms of a frame transfer, as the stock driver needs |
| Capture block interrupt (line 14: event bits of 0xb00c) | from the handler 0x0202efa8; the events themselves come from the bench's capture model |
| Hardware JPEG decoder (0xc000..): baseline 4:2:0 / 4:2:2, tables from 0x66400, output NV21, done at once, interrupt line 22 | the SDK's reading of the block (re/soc/jpeg.md, src/jpeg.c) and this camera's driver (0x02031c80..0x02032570); nearest-pixel scaling and the timing are **invented** (core/src/jpeg.rs). Shows the boot logo |
| Frame start: 0xc800 bit 1 cleared when a frame starts, a start during a frame ignored | **invented**, from the driver (0x0202e26c, 0x02033a60); without it each tearing pulse restarted the frame |
| Compositor (0xc800..), for every program: orders 0 to 5 and 7; the sizes 0xc810, 0xc820, 0xc928, 0xc92c, matching or not; the error when the pixels run out; the two overlays with palettes, opacity and packed runs, alone or on the picture, not turned by the order, spoilt or absent when they do not lie inside of what goes out; no scaling, whatever is asked | measured or seen on the camera (docs/hardware/soc/display.md). The twelve pages of `rust-sdk/compositor` look here as in their photographs, but for the cells named under "Unverified" |
| The packer (0xd000..), backwards too | result and time measured on the camera (docs/hardware/soc/copy.md); its interrupt, line 27, and its failure when there is no room: read from the stock code |
| Main picture smaller than the screen, its place at 0xc824 (stock Play Back page) | read from the values the stock firmware writes there; black beside it is **inferred** from the overlay alone, which stands on black |
| Memory-to-memory DMA: source, destination, length at base + 4, + 8, + 0xc | read from the stock code; the overlay layer (status bars) stays empty without it |
| l.rfe gives back the compare flag and carry as well as the registers | OpenRISC ESR; without it random wrong branches switched the camera off |
| Camera, I2C sensors, frames: the bench's `--sensors --dvp --scene PICTURE` (a PPM gives colour) | **invented** (lab.rs); in stock mode `--sensors` hands the I2C bus to them |
| Supply at power-on | a start from the flash finds the power chip as after a power-off (0x40 = 02, 0x44 = 10, from the SDK's notes; the other bits the stock firmware sets are clear: **inferred**), and the lab sensors require PM 0x58 bit 3 and 0x40 bit 4. In stock mode they also require SPR 0x8868 bit 5 (selector 0, [already on before the stock probe](../re/sensor/sensorid.md)). This dependency is **inferred**. A sensor asked less than 500 ms after selector 0 comes on does not answer: **invented**, below the 525 ms that Julien Dorra's program waits on the camera. Prompted by Julien Dorra's report of a program whose sensors worked in RAM but not from the flash; which bit really feeds them is unknown. RAM launches start with the supplies and selector 0 on, as after the stock boot. A sensor addressed without it is reported in the log |
| SD card: with `--sd IMAGE` the bench's card (invented) takes the SD registers; without, a card that never answers (bits 16 and 19 of 0x9880, as research/sd.md records bit 19) | **invented** |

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

**Not working** (checked 2026-12-22 with `tools/stock-tour.sh` after merging the two stock-mode lines of work): taking a photo or
recording (the stock firmware streams the sensor straight into a second encoder block at 0xb800, unmodelled; the capture model
rejects its 640 x 360 mode), zoom in the viewfinder (a green band), no sound check. Play Back shows "Pas de fichiers" with an empty
card. The web page's "Stock firmware" (`?prog=stock`) has no camera or card. No key press other than UP/DOWN/SHUTTER/BACK/M was
tried by the tour.

### Bench models and the paper

[core/src/lab.rs](core/src/lab.rs) holds the models the experiments needed, each off unless asked for; with none of them the emulator is
exactly the plain one (the DOOM session is unchanged). Each option also has the name of the environment variable the experiments'
C copies read, so their scripts set `VPCEMU_*` as before:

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
| (none) | `VPCEMU_IRQ=on,...` | interrupts for RAM images (`on` by itself as soon as a program lets them in, bits 1 or 2 with bit 14 of SPR 0x18): controller 0x4800..0x480c, timers 1..3, vectors 0x50 and 0x80, `l.rfe` (words in `core/src/irq.rs`) | registers from the stock firmware; what the CPU does with registers, flags and enable bits as measured on the camera with `on`; the other words are invented variants; the delay to the handler is drawn from the figures measured with I8 (which interrupt is late is **invented**) |
| `--alarm-wake` | `VPCEMU_ALARM_WAKE=1` | a start from the flash by the clock's alarm: marker `RTCA`, bits `21` of power register `58`, the alarm still pending | the first two from the stock alarm function (`0x02036228`); that it is still pending is **invented** |
| `--timer3` | `VPCEMU_TIMER3=1` | timer 3, 0x9830..0x9838, free running | the stock set-up 0x020290b0 |
| `--paper-sensor MODE` | `VPCEMU_PAPER` | PA7 reads 0 while PB6 is high and there is paper: `present`, `none`, `out:T` | measured on the camera (printer2) |
| `--i2c W:R:V` | `VPCEMU_I2C` | an I2C device answering V for register R | **invented**; controller behaviour guessed from stock code |
| `--sensors`, `--sensor-log FILE` | `VPCEMU_SENSOR=1`, `VPCEMU_SENSOR_LOG` | two ID 39 sensors at 42, page register fd, power-downs PD1 and 0x8868 bit 12 | **invented** |
| `--dvp`, `--dvp-ms MS`, `--dvp-stall N` | `VPCEMU_DVP=1`, ... | capture block writing NV21 test-pattern frames | **invented** |
| `--scene FILE` | | with `--dvp`: frames made from this 640 x 480 picture (binary PGM or raw luma: grey, chroma 128; binary PPM: with its chroma, nearest sample), box-averaged for the scaled path, mirrored | **invented** (rust-sdk/pd1000; the colour is new) |
| `--selfie-scene FILE` | | the same for the selfie lens (sensor 1) alone; without it both lenses see `--scene`. The page does it too: its test scene shows a made-up face to the selfie lens, and choosing two picture files gives the second to it |
| `--usb DIR` | | a computer on the USB cable (core/src/usbhost.rs): the MUSB registers and packet RAM as the SDK's driver uses them, and a host that enumerates, asks the debug link, reads and writes a disk, takes video frames (written to DIR as JPEG) and sound (audio.raw), then stops as if unplugged | the host follows the USB standards; the controller is **invented** from appotech-sdk/src/tusb/dcd_apx.c; no timing, no errors |
| `--te-ms MS` | `VPCEMU_TE_MS` | the panel's tearing-effect event every MS | **invented** |
| `--head-log FILE` | `VPCEMU_HEAD` | 384-dot head: shift register on PD13/PD15, latch PB5, strobe PA9 with PB6; P/M/L/S/X event lines | **invented** (the usual interface, as the stock driver drives it) |
| `--paper FILE.png` | (`PAPER_STRIP=1` on the page) | the printed strip, written at the end of the run | **invented**, see below |
| `--sd FILE`, `--sd-out FILE` | `VPCEMU_SD`, `VPCEMU_SD_OUT` | an SD card on the SD0 controller (0x9880..0x98a4) holding the image FILE (whole card, sector 0 first: MBR or bare volume); `--sd-out` writes the card back at the end if the image wrote to it | **invented**, see below |
| `--boot-card` | | with no program: power-on starts in the BootROM's card routine (0x00103834) whatever is in the flash; the image is raw on the card, `--sd FILE` | the routine is the real one; the camera tries the flash first ("Power-on" above) |
| `--sram-noise` | | the chip's SRAM holds noise at power-on instead of zeroes | |
| `--guard-boot` | | with no program: the pin guard judges from power-on, as it does for our programs, not only after the stock boot | |
| `--restart` | | on a watchdog reset that a program asks for, the camera switches on again from the flash (default: the run ends). That the RAM, the on-chip RAM and the power chip keep their contents is **invented**; the BootROM's start-up clears none of them |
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

The SD card (`--sd`): both the controller and the card are **invented**, written from what the SDK driver
([sd.c](https://github.com/jonathanperret/appotech-sdk/blob/vision-211646/src/sd.c)) and its notes ([research/sd.md](../re/soc/sd.md), which decode
the stock firmware's use of the controller) expect; nothing here was measured, so it shows that the driver, FatFs and what sits on
them work against the driver's own reading of the hardware, not that the hardware behaves so. The register reading is in the "SD card"
section of [lab.rs](core/src/lab.rs): status bits in CONTROL (15 data done, 17 command done, 19 no reply, 20 DAT0 high, 22:21 the write
token, 10 = accepted), a mode in EVENT bits 2:0 sends the command, EVENT bits 15/17 acknowledge, short replies read from ARGUMENT, long
ones (CID, CSD) written to the LONG_RESPONSE address (SRAM 0x2000) with the bytes of each word reversed, one DMA block per arm, filled as
soon as the card has it (so CMD18's read-ahead fills at once). The card: SDHC whatever the size (block addresses, CSD version 2, size
rounded up to 512 KiB), answers CMD0/2/3/6/7/8/9/12/13/16/17/18/24/25/55 and ACMD6/13/41/51 (CMD6 grants high speed), never busy,
no timing, no CRC errors; anything else gets no reply. Writes change the copy in memory only. With `-vv` every command and its reply is
logged; the end-of-run line counts commands and blocks. [tools/mkfat32.py](tools/mkfat32.py) makes a FAT32 image, with long names where needed, without mkfs.fat
(and lists one: `--list`). Checked on 2026-12-21 with three SDK images built for this board: `examples/sd-boot` lists
`0:/APPS/pd1000.elf` (made by `../rust-sdk/pd1000`) and starts it on SHUTTER, and by itself
through `AUTOBOOT.TXT` (behind an MBR and on a bare volume); `examples/sd-write-test` (built with `APX_WT_START_SECONDS=1
APX_WT_FILE_MIB=3`, partition at sector 63) passes its 22 steps with no error or retry, raw CMD24/CMD25 and FatFs files, and leaves the
MBR and the gap as they were.

    python3 tools/mkfat32.py card.img APPS/pd1000.elf=pd1000.elf            # APPS/AUTOBOOT.TXT=@pd1000.elf starts it hands-free
    target/release/vpcemu ../rust-sdk/launcher/build/launcher.elf --sd card.img --seconds 12 --key 3:SHUTTER:0.2 --shot 11:pd1000.png -v

(pd1000 itself also wants the photo-print and pd1000 bench: `VPCEMU_SPR` as `PD1000_LAB` in [web/app.js](web/app.js), `VPCEMU_TIMER3=1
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
on demand, `gh workflow run pages.yml`) with GitHub's Pages actions: it builds `vpc.wasm`, and takes everything else from this repository:
the page files, the programs (the `.elf` files `copy-assets.sh` names), the stock firmware dump and `web/camera.png`. `assemble-site.sh` lists the files.
The hardware reference is published with it, at https://code.jonathanperret.net/vision-print-cam/hardware/: `../docs/web/build.py` makes its pages from `docs/hardware/`, and
a link there that leads nowhere stops the publishing.
Until 2026-12-23 the built page was kept in a `gh-pages` branch.

### Keys

| Keyboard | Camera key |
|---|---|
| Up, W | UP |
| Down, S | DOWN |
| Left, A | BACK |
| Right, D | M |
| Space, Ctrl | SHUTTER |
| Return, E | PRINT |
| Esc, P, Tab | POWER (held 2 s: most programs switch off; the emulator stops, "Restart" starts again) |

A program can have its own mapping (`keyboard` in its entry of `PROGRAMS`) and its own notes on the page.

The same keys are on the page as buttons placed as on the camera (UP, DOWN, POWER left of the screen; BACK, M, PRINT right of it;
SHUTTER on top), for mouse and touch. One key at a time: the key pressed last wins, as in the C emulator. Sound starts at the first
key press or click (browsers demand a user gesture); the "Sound" button mutes. The line under the screen shows frames per emulated
second, emulated speed against the wall clock, the CPU clock and the time one screen refresh spends emulating.

Pacing: each animation frame runs the emulated time the wall clock has advanced, at most 50 ms; beyond that (slow machine, hidden
tab) emulated time is dropped rather than caught up. The C window uses 100 ms; 50 keeps the keys more responsive when the host is slow.

## What is checked

`cargo test -p vpc-core` (also part of `cargo vpc test`, on GitHub): the caches, the keys, the watchdog, the refused writes, and the start through the BootROM
([bootrom_tests.rs](core/src/bootrom_tests.rs)): a valid flash, an invalid one with a card and without, the restart by the watchdog, the hidden KiB (loads give
zeros, the two `l.rfe`, `hidden.rs` is what the listing gives, the camera's runs come out the same).

The rest of this section: by hand only since 2026-12-23 (owner), for work on the emulator that should change nothing, such as making it faster
(the script says how):
`tools/check-equivalence.sh OUTDIR` runs one scripted session ([tools/session.sh](tools/session.sh), 17 emulated seconds of `doom.elf`;
ten screenshots; WAV) in the native build and the wasm build under node, and compares the native run with
[tools/session.ref](tools/session.ref), recorded with this emulator on 2026-12-23. The earlier recording came from the C emulator, before its
removal on 2026-12-21, and matched until the DOOM image itself changed. When the emulator was changed to take one file format for programs only (`.APX`, until 2026-12-24), the other ten
programs and the stock firmware gave the same machine state (cycle count, PC, picture, RAM and registers) as before. Recorded once more when the
camera's measured timing went in, the same day. Results of 2026-12-20,
when both emulators still existed:

- **C against native Rust**: the ten screenshots are pixel-identical, the WAV is identical (224,001 samples, 182,704 of them
  non-zero), and stderr is identical line for line after removing program name, file paths and host timing: 210 UART lines with
  their emulated timestamps, the emulator's own log lines, and at each screenshot time the same cycle count, PC, frame and pixel
  counts and the same hashes of the picture, the 4 MiB of RAM and the 32 registers.
- **Native Rust against wasm (node)**: the same trace lines (cycle count, PC, picture, RAM and register hashes) at the ten times.
- **Programs in wasm (node, no browser)** (`node tools/program-check.mjs`): the Rust example draws its picture and panics on SHUTTER, the
  Rust demo shows its menu and opens FIRE, the launcher lists the two programs of its memory card and starts one: console text and picture, at fixed emulated times.
- **Page in headless Chrome** (`node tools/browser-check.mjs OUTDIR`, own throw-away profile, sound muted): the image starts by
  itself from the fetched assets; key presses sent to the page reach E1M1 and walk, turn and fire; the picture is on the canvas
  (screenshots in `OUTDIR`); sound start is reported after the first key (the worklet loaded and connected); an on-screen key goes
  down and up with the mouse; touching `web/style.css` reloaded the page; `?prog=` and
  the menu choose the program; no console error, warning or exception.
  It waits in emulated seconds, so a slow machine does not fail it (tried with the browser slowed to about 40% of real speed).

Speed on 2026-12-20, on an 8-core Apple Silicon Mac that other jobs kept heavily loaded (load average 20 to 170), so counted in
CPU time, not wall time; wall-clock figures from that day mean nothing (0.1x to 1x for all three):

| | CPU seconds for 5 emulated seconds | Emulated seconds per CPU second |
|---|---|---|
| C emulator, `-O3` | 2.10 | 2.4 |
| `vpcemu`, release | 2.48 | 2.0 |
| wasm under node 24 (including start-up and hashing) | 3.06 | 1.6 |

Headless Chrome, at load average about 60, spent 8 to 13 ms emulating per 16.7 ms screen refresh and showed 100 % speed and 35 frames
per emulated second, apart from the first seconds after loading and one second at 62 % when the sound started.

- **The experiments** (2026-12-21): each `run_emu_checks.sh` of sensorid, preview, printer1 to printer4 was run with its C copy, then
  with this emulator: the same verdicts ("problems: none" everywhere), and every aggregated write list, report, phase trace and head
  check file identical, every screenshot pixel-identical. The logs differ only by this emulator's own summary lines and by which
  registers the "unmodelled SPR" log lines name (the copies listed slightly different registers as known). A printer4 run's write
  trace (5.1 million lines) and head log were also compared byte for byte: identical.
- **The paper**: the printer4 run draws its 48-line pattern with "HELLO" readable, plus the 80-line feed (128 dot rows); the page shows
  it after PRINT and empties it on Tear off (browser check). Not compared with a real print beyond that orientation.

## What is not checked

- Nobody has seen or played the live page; it was only run in headless Chrome. Sound was never heard: only that the audio path
  starts without error and that the samples are the C emulator's.
- Touch input (the buttons use pointer events; only a mouse press was simulated), drag and drop (only the file input), Safari and
  Firefox, phones, a server other than `serve.py`.
- Sound quality in the page: the worklet resamples 16 kHz by linear interpolation and keeps 60 to 250 ms queued; when the page
  runs below 100 % speed the sound must break up.
- Speed on a slower machine. There is no frame skipping and no shortcut for idle loops: every instruction is interpreted.
- Against the C emulator, only the DOOM session, the experiments' checks and the first-light payload were compared. Code paths the session does not reach (exceptions, flash program and
  erase, 18-bit pixels, the PIO-only screen path of the first-light payload, power-off) were ported line by line but not exercised
  against the C emulator.
- Everything listed as unverified below (instruction timing beyond the calibration loop, frame transfer
  time, YUV arithmetic, panel details) is unverified here in exactly the same way.

## What is modelled, and where each fact comes from (the C emulator's notes, unchanged by the port)

- **CPU** ([cpu.rs](core/src/cpu.rs)): OpenRISC ORBIS32, little endian, no delay slots, `l.jal`/`l.jalr` link PC+4 (docs/TOOLCHAIN.md
  and SOC_IDENTIFICATION.md of the reference project; the BootROM disassembly has no slot instructions either). All instructions that
  occur in `doom.disasm` and the first screen test's disassembly, plus `l.cmov`, `l.ff1`, `l.ext*`, `l.rfe`, `l.addc`, the multiply-accumulate
  ones, `l.lwa` and `l.swa`. Odd cases do what the camera did when tried ([re/cpu.md](../re/cpu.md)): an unaligned load or store is
  **skipped** (and logged), and so are `l.sys`, `l.trap` and unknown instructions; `l.adrp` raises the illegal-instruction exception; a division by
  zero gives 0. Not copied: the overflow bit of SPR 0x18, and the CPU stopping on a load from nowhere or a jump
  to an unaligned address (here an exception, which is easier to debug).
- **What the caches hold** ([cache.rs](core/src/cache.rs)): an option, `--cache-contents` or `VPCEMU_CACHE_CONTENTS=1` (`tools/checks.sh` uses it; a run takes
  about 1.4 times as long; the time inside the emulator does not change, and the web page does without). Old instructions go on running until the cache is
  emptied, stores wait in the data cache, and a DMA sees the RAM. The log says `OLD CODE`, `OLD DATA` or `NOT WRITTEN BACK` where that matters.
  `--after-stock T` launches the program from the stock firmware's RAM and caches, T seconds after its power-on. Measured: sizes, a store loads its
  line, how the instruction cache is emptied. **Inferred**: the way not used last is replaced; the on-chip RAM is not cached (the stock routines skip it);
  `0x180c` leaves its lines; `0x1814` writes back, then drops (re/cpu.md); `0x1804`, which nothing calls, drops; `0x2008` with the cache on does nothing;
  a reset empties both; the loader's stores go through the data cache, and all have reached the RAM at the jump, since `tools/ramlaunch.py` reads
  everything back and 8 KB more. It gives the camera's results of 2026-12-24: builds from before the fix run old code from the stock firmware, also with
  the data cache or the interrupts seen to, and not once the instruction cache is emptied.
- **Exceptions**: the SDK's layout (sdk/src/exception.c): 16-byte slots at address = vector number (0x20 bus error, 0x70 illegal
  instruction), EPCR/EEAR/ESR in SPRs 0x20/0x30/0x40. A fault with no handler installed stops the emulator. **No interrupts** in RAM
  launches: the SDK is polled throughout and keeps the interrupt mask (SPR 0x4800) closed.
- **Memory**: DDR 0x02000000 + 4 MiB; on-chip RAM 0..0xffff (the camera has 0..0x4fff: `re/cpu.md`); BootROM 0x100000 + 64 KiB from `dumps/bootrom.bin`, read
  and executed ("Power-on" above). Anything else is a bus error.
- **Launch state** ([launch.rs](core/src/launch.rs)): the program's pieces put in RAM and the rest of them cleared, everything else left as noise. A file without our
  note, for another board or with a wrong checksum is refused, without an option to load it anyway (`--ram` and `--entry` start anything);
  entry with r3 = 0x02000000 and r9 = 0x102564 as the BootROM's 0xCB helper at 0x102530 does, r1 just
  below the loader's stack 0x4f6c. Registers start with the values the first screen test (removed since) read from the real camera in loader mode
  (logs/lcdprobe-20261220-165202.json, "before"), the PM chip likewise, plus the 96 MHz PLL pair and timer set-up that sdk/src/clock.c
  insists on. RAM outside the windows is filled with pseudo-random bytes (on the camera it holds old data).
- **Time**, measured on the camera on 2026-12-23 ([re/cpu.md](../re/cpu.md)): multiply and divide 16 cycles; a load or store 1, after which the memory
  stays busy (3 cycles from the start of the access, on-chip RAM 2) and only the next access, or a reader of the loaded value, waits; a data and a code cache of
  8 KB each (2 ways, 16-byte lines), a miss 38 or 39 cycles more, 23 more again when the line replaced had been written to. Run by `cputests`, this gives the
  camera's figures within 6 %. Always as if both caches were on. Not modelled: DMA slowing the CPU (3 % at most while a frame goes out).
  Otherwise one cycle per instruction, three more for a taken branch or jump. That reproduces both figures research/clock.md gives for
  the SDK's calibration loop (2390 ticks at 96 MHz, 1593 at 144 MHz) exactly. The CPU frequency follows the PLL1 coefficient (SPR
  0x885c / 2). SPR 0x9804 is the 14-bit 32768 Hz counter. The DOOM image reports 35.0 frames per second, as on the camera.
- **Screen** ([panel.rs](core/src/panel.rs), LCD part of [soc.rs](core/src/soc.rs)): bytes through SPR 0xa858 with the command/data
  line on PE2; frames through the compositor ([compositor.rs](core/src/compositor.rs): trigger a800 bit 1, completion a804 bit 3
  and c80c bit 0) converted with full-range BT.601 to RGB565 and fed to the panel. Panel: 2a/2b/2c/3c, 36, 20/21, 3a (16 and 18 bit),
  10/11, 28/29, 34/35, 01, the reset line (SPR 0x8874 bit 8) and the backlight (PM register 0x54 bit 6): the picture is black unless the panel
  is awake, on and lit. Its memory keeps the picture over a reset (**assumed**: the camera showed flashes of the last program's picture, 2026-12-24)
  and starts as magenta and green stripes; the log says so when the panel is lit with pixels not written since the reset, and when it is reset
  with the backlight on. The view is the owner's: panel origin top right, 240 axis down, 320 axis right to left.
  The panel's pins: PE3 gives the tearing pulses (period measured, or that of `--te-ms`; 1.1 ms high, the datasheet's 1.0 to 1.3) while they are on and the panel is awake. With selector 16 at 0
  a program can drive the bus itself: a byte on PC5..12 is taken when PE1 rises while PE4 is low, PE2 telling commands from data. The panel answers no read, as on the camera.
- **Keys**: ADC channel 3 converts the ladder's value, 1023 with no key; see `--ladder` and the ADC's lines in the table above.
- **PM chip** (SPRs 0x88e0/0x88ec: its registers, and the clock and memory the stock firmware keeps there; its alarm, command 51, raises bit 1 of 0x88e0 when the count reaches it with bits 21 of register 58 set, **invented**), **watchdog** (0x880c; a write of 0x39 stops the
  emulator as a reset, and so does going unfed for 0.46, 1.82, 7.31 or 29.1 s with selector 4, 5, 6 or 7, checked every millisecond; `--no-watchdog`
  turns that off. The periods were measured on another camera with this SoC, `re/soc/watchdog-power.md`), **UART** transmit, **SPI
  flash** (JEDEC 5e4015, read, status; program and erase only change a copy in memory), **audio DAC** (blocks by DMA with the one-deep
  queue of sdk/src/audio.c).
- **Refused writes** ([guard.rs](core/src/guard.rs)): a program that would damage the camera is stopped, and the write is not carried out: the
  strobe PA9 or a motor phase raised without the supply PB6, PB6 switched on while PA9 is high, any of them pulled up or forced high, PE15
  changed, PA9 high for more than 1 ms, PB6 on for more than 20 s, the SPI flash erased or programmed. Only changes are judged, and
  switching off never is; the stock firmware is not judged. `--no-guard` turns this off, `--allow-flash-writes` the flash rule alone. It does
  not know source files: which one may write which register stays with the programs' own checks. The limits are ours, not the hardware's.
- **Stubbed**: USB reads as "no host" (no bus reset, no interrupts; the PHY reports ready; no APXD). SD card not modelled (the image
  reports "SD: NOT READY"). GPIO, pin mux, clock gates, cache control, compositor coefficients, codec registers: plain storage (`-vv`
  logs the first access to each). Battery ADC channels 9 and 11 return 600 and 246; a launch finds 800 as the calibration word at 0x1fec and a clock set to 2026-12-24 12:00 (**invented**). Sensors, printer, capture: only the bench models
  above, when asked for. Any other register is logged once with the PC and behaves as storage.
- **Compositor, logged once and left out**: the scaler off (bit 7 of c818; done as if on), a background with a place (bit 4), bits 11 and 12 (light blue a little
  bluer on the camera), the colour adjustment (bit 13 with c838 other than 4000), gamma tables, the matrix, other output formats, options of c85c but the
  one that hides, order 6 (coloured bars on the camera; black here), a picture at a negative place. After an error the window is left as it was here; on
  the camera it comes out in one light colour. That c81c is not 0 at power-on is **inferred**: with 0 the colours are gone, and the stock firmware shows
  colours without writing it. The colours' stream for sizes that do not match, and a linear mix for the opacity, are inferred too. Sending does not
  slow the CPU's memory accesses here; on the camera order 4 does, by 40%.
- **Unverified**: frame
  transfer time for other sizes than the whole screen's 11.8 ms, measured (one LCD clock per byte); the compositor's YUV arithmetic; MADCTL beyond 0x00
  and 0xa0; the panel's state at launch; r4/r5 at entry; the watchdog's periods on this camera, and selectors 0 to 3,
  which were never timed and do not expire here; what survives a watchdog reset (the emulator stops, or restarts with `--restart`).

## Differences from the C emulator

- The flash copy is only allocated if an image programs or erases it; reads without a dump give `ff` either way.
- The compositor is written anew from what the camera does (2026-12-26). A read past the end of the memory area gives 0.
- `log_once`, the UART line buffer and the audio queue are the same fixed sizes; the core counts BootROM reads, flash bytes and
  register accesses for the final report line.
- The interpreter keeps the registers in a local copy and reaches RAM through a raw pointer inside `Emu::run` (each access after
  its own bounds check); the rest of the core is safe Rust.
