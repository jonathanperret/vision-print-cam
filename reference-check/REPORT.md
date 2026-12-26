# Reference check: is `docs/hardware/` enough to program the camera's harder devices?

Short answer: **yes for the five items, in the emulator.** Every item was written from the reference's text alone and runs in `vpcemu` with the result shown below. Two things stop this being a verdict on the camera. First, the reference itself counts an emulator run as "not tried" (`docs/hardware/README.md`, "How far to trust it"), and the emulator's SD controller, card, panel timing and sound level are, by its own README, its author's readings. Second, one example in the SD page does not work as written (finding 1).

Nothing was run on a camera, and nothing was written to any flash except the emulator's copy in memory.

## What was read, and how

- Read: `docs/hardware/` (README, `soc/*.md`, `camera/*.md`, `open-questions.md`) and `emu/README.md`. Nothing else in the repository: no source, no other notes, no disassembly. The emulator loads its own BootROM and stock flash dumps from `dumps/` at run time; item 4 needs the BootROM, which the reference takes as given.
- Tools: `binutils-or1k-elf` 2.42 from apt (the version `programs.md` names), and `vpcemu` built from `emu/` with `cargo build --release -p vpcemu`.
- Programs are in `reference-check/tests/`. `python3 reference-check/tests/run_all.py` rebuilds all five, runs them and checks each result (below). The checks pass at the time of writing.

## Results

| # | Item | Result | Evidence (all in `vpcemu`) |
|---|---|---|---|
| 1 | A picture of our own drawing on the screen | **Works** | `01-screen/screen.png`. Pixels: (0,125) = (255,207,206), the pinkish white square; (40,125) and (0,150) black; (319,50) white. Log: `backlight ON (PMIC 0x54 = 61)`, 76800 panel pixels. The same screenshot is byte-identical with the emulator's cache model on. |
| 2 | Timer interrupt whose handler changes the screen | **Works** | `02-timer-irq/irq.S`: timer 1 at 1000 Hz, line 1 to vector `0x50`, handler flips a 64 × 64 square every 500 ticks. Sampled every 0.1 s over 4 s: 7 flips, centre value between 33 (dark) and 247 (light), at the 0.5 s period. Images `irq_dark.png`, `irq_light.png`. |
| 3 | A file's worth of data written to the card and read back | **Works**, as raw sectors | `03-sd-rw/sdrw.S`: 4096 bytes (sectors 1000–1007) written, buffer cleared, read back. UART `m=00000000 e=00000000` (mismatches, errors). The card image written out by the emulator holds the right bytes in all 8 sectors. Not a FAT file: the reference has no file-system page. |
| 4 | A program of ours started from a flash image, through the BootROM | **Works** | `04-flash-boot/`: `make_image.py` builds the 2 MiB flash from the header table of `soc/boot.md` (least header: `BLDR`, flag `0x04`, load and entry `0x2000`, one command `03`). Log: `BootROM: start-up source 5, the flash`, then `PMIC write 40 = 06`. UART: `FLASH BOOT OK`, a dot every 0.5 s, no watchdog reset. |
| 5 | Sound | **Works** for playback; recording not tried | `05-sound/sound.S`: one second, 16000 samples at 16 kHz, of a 1 kHz triangle (amplitude 8000), played by the codec with the start and playing steps of `soc/audio.md`. The WAV matches the computed samples exactly (maximum error 0), with 1000 rising zero crossings and rate 16000. Bit 2 of `0x9150` came at 1.01 s. |

## Findings

Each finding says whether I **saw** it in a program's output (O) or **inferred** it from the text (I).

### Wrong, or not working as written

1. **(O) The SD read path, as the reference's example writes it, does not read.** `sd.md`, "Reading sectors" step 1 sets bit 4 of `0x9884` (receive); "A command" step 3 and the example's `sd_command` then write the reply kind to `0x9884` as the whole register, and step 2 writes `0x20000` (acknowledge bit 17) the same way. Both clear bit 4, so the transfer never starts. I ran the example's exact sequence (`03-sd-rw/variant/sdrw_kind1.S`, log `result-literal-example.log`): **0 blocks read**: the UART showed `SD CK W` (the writes finished) and nothing after it, and the watchdog ended the run at 1.82 s. The text says the example read sector 0 "with no complaint"; I could not reproduce that. Writing bit 4 together with the kind, `0x11`, fixed it (item 3). Fix the text: the read's kind must be written with bit 4; and say whether a write of 0 to bit 4 (which every acknowledge does) stops a transfer that is starting. The text "clear only the one meant, by writing 0 for the other" does not settle it. Caveat: the emulator's SD model is its author's reading (`emu/README.md` calls the controller and card "invented"), so this shows the text is inconsistent, not what the controller does.

2. **(O, with a reference gap behind it) The volume's effect is not stated, and the example's comment about it is unsupported.** `audio.md`, "Playing", sets codec register 3 to `0x4000` with the comment "the volume: half of the full level". Nothing in the reference says what the level scales, or how. The emulator's WAV is at full scale (scale factor 1.00000), because its own README says the level changes nothing in the sound. So neither source supports "half". The page should either say what the level does, or drop the comment.

### Unclear or incomplete

3. **(I) "old" is undefined in the reset line.** `camera/screen.md`, "Set-up" step 1, writes `0x886c = (old & ~0x38000400) | 0x10000400`. Is `old` the value read just before, or the value after the first write of that step? I read it fresh at each step; the panel reset worked.

4. **(I) Mask and bit notation are easy to confuse.** The examples' helper `clrb number, mask` takes a mask, so `clrb 0x0018, 6` clears bits 1 and 2, as the text says (`soc/overview.md`, step 1). Read as a bit number, `6` means bit 6, and `clrb 0x9880, 2` in the SD example clears bit 1. The examples are the only place masks appear. The page should say "mask" wherever it writes one.

5. **(I) The minimum power-on steps for a program that uses no supply are not stated.** `camera/power.md`, "Turning on", lists ten steps and says the first program after power-on "must secure the supplies, before anything that takes time". Item 4's program does steps 1 to 3 (PA9 and PB6 low, bus on, register `0x40` = `06`), since it uses no sensor, microphone, screen or PSRAM. The emulator gave no warning. Whether the rest are needed for a program that uses none of those is not said.

6. **(I) The start-up assumes a running PSRAM; a flash start does not have one.** `programs.md`, "The start-up of the examples" assumes the PSRAM runs. Items 1, 2, 3 and 5 are launched with it (as the loader does), and item 4 runs from on-chip RAM, which needs none. The reference's way to start the PSRAM from a boot header (`boot.md`, "Code before the load") is not tested here.

7. **(I) Missing: a file-system page.** `docs/hardware/` mentions FAT only in passing (the boot sector's `eb` jump). Item 3 is therefore raw sectors.

8. **(I, my own deviation) Backlight before the first frame.** `screen.md` says to light the backlight after the first picture is sent. In item 2 I lit it before the frame loop, and the emulator logged `panel: lit with an old picture on 76800 of 76800 pixels`. That is the warning the reference gives; the page is right and my order was wrong for a clean start.

### Confirmed as written

These worked in all the programs without change to the text:

- Start-up of `programs.md`: `r0`, stack, interrupts off, watchdog fed, PA9 low before other pins, caches emptied and on, the clock change to 144 MHz (`0x885c` = `0x112a8800`, `0x8858` = `0x1123`), UART divider 1249 for 115200 at 144 MHz. The UART line in each run says 115200 baud.
- Build recipe of `programs.md` (`.nodelay`, `--reverse-bytes=4` on `.text`, `.word` tables in `.text`, bytes in `.bytes`, `-Ttext`): all five built and ran.
- Screen frame steps 3–10 of `display.md` with the forty filter words, `0xc818` = `0x52081`, PE2 high before the frame, "write memory" last: the picture is right.
- Cache write-back by range (`cpu.md`, `0x180c` / `0x181c`): with the emulator's cache model on (`--cache-contents`), no `OLD DATA` or `NOT WRITTEN BACK` message in any run.
- Timer 1 at 1000 Hz (`0x3809`, period `1124`) and the interrupt set-up of `interrupts.md` (stub at `0x50`, `0x0050` = 0, bit 14, line 1, vector `0x50`).
- Least header of `boot.md` for this camera's flash.
- SD set-up, command and write steps (`sd.md`): the write path works as written.
- Audio start and playing steps of `audio.md`, with rate code 6 at 144 MHz giving 16000 samples a second.

### Not tested

- Item 5 recording; the microphone.
- The level's effect on amplitude (no evidence either way; see finding 2).
- Item 4's power-on steps 4 to 10, the PSRAM start from a header, the CRC and scrambled flash.
- Anything on a camera.

## Limits of this check

- The emulator and the reference come from the same project, and the emulator's README lists many of its behaviours as "invented" or "inferred". Agreement between the two is therefore not independent evidence. What the programs do show is that the reference's text, read alone, is consistent enough to produce working code, and where it is not (finding 1), the emulator shows it.
- The emulator checks some things itself (clock gates, cache write-back, pins). Those checks ran quietly in every program, which is what the reference's rules require.
- Item 3 used raw sectors, not files. Item 4 used the least header and the flash's read command only.

## Files

- `tests/01-screen/screen.S`, `tests/02-timer-irq/irq.S`, `tests/03-sd-rw/sdrw.S`, `tests/04-flash-boot/boot.S` with `make_image.py`, `tests/05-sound/sound.S`: the programs. Each has its `build.sh` (in 04, the image is built by `make_image.py`).
- `tests/run_all.py`: rebuilds, runs and checks all five. It needs `or1k-elf-*` and `emu/target/release/vpcemu`.
- Evidence: `01-screen/screen.png`, `02-timer-irq/irq_dark.png`, `irq_light.png`, `04-flash-boot/boot.png`, `03-sd-rw/variant/result-literal-example.log`.
- Generated and ignored by `tests/.gitignore`: objects, binaries, card and flash images, logs, the WAV.
