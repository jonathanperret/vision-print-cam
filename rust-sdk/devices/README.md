# devices: sensors, printer, memory card and flash from Rust

An example program, and the checks, for the four modules added to [`apx`](../apx) on 2026-12-23: `camera`, `printer`, `card`, `flash`.
It ran on the camera on 2026-12-23 (below). Underneath are: for the sensors, Rust ports of photo-print's C files, first run in
`preview-rs` (on the camera in `devices` since build `ef3c1ac2a99b3948`, below); for the printer, a Rust port too (`apx/src/printhead.rs`, `photo.rs`); the SDK's
one-bit card driver (`re/sd-pins.md`); and the flash set-up, which writes the same registers with the same values in the same order as the reader
`tools/camdump.py` used to dump this camera's flash (compared line by line with `tools/flash-reader/flstub.py`, 2026-12-23).

| Key | Action |
|---|---|
| SHUTTER | take a 640 x 480 photo and save it on the card as `/PHOTOS/IMG0001.BMP`, then the next free number |
| PRINT | take a photo and print it |
| UP | print a page of text and greys |
| DOWN | move the paper on, 80 lines |
| M | the other lens |
| BACK | what the flash and the card hold; on that page SHUTTER is the USB disk (ran on the camera) and PRINT the webcam (ran on the camera) |
| POWER held 3 s | back to the launcher if it started the program, or else off: the screen goes dark at 3 s, the rest happens when the key is let go |

Only SHUTTER writes to the card: a new file, and the directory the first time. Nothing can write the flash.

## USB (both ran on the camera)

**Disk on the camera** (2026-12-24, build `fb1c0807090b1799`, a Mac, the 2 GB FAT32 card): mounted by itself; 4 MB written at 733 KB/s, read back
after a new mount at 1895 KB/s, identical; ejected from the Mac: the page closed, the debug link came back, the card was mounted again.
25031 blocks read, 9220 written, 0 errors. Not tried: pulling the cable, Windows, Linux.

**Webcam on the camera** (2026-12-24, build `01e4e05d3709de56`, a Mac, no driver): 640 x 480 at 12.3 frames per second with one gap of 161 ms in 8 s,
sound at 32 kHz from the microphone; also in QuickTime (owner: "works great"). The first run of the hardware JPEG encoder and of the microphone on
this camera. When the camera is swung, upright lines lean and bend: that is the sensor reading its rows one after the other (rolling shutter),
about 32 ms from top to bottom by the timing in `appotech-sdk/research/camera-controls.md`. It is not tearing: no frame of the owner's recording has a break. Not tried: Windows, Linux.

**Its second build on the camera** (`b9de8dc526bbd1d2`, same Mac, Photo Booth): the picture on the screen, but no video on the computer. After a
computer closes the video in the middle of a frame, the SDK's endpoint stays claimed or busy and nothing more goes: the emulator's computer,
closing and reopening that way, gives the same log, also with the first build. So the fault was there all along; that macOS closes like this is
inferred. `apx::webcam` now resets the endpoint and logs its state (`apx: webcam: no frame for ...`, then `uvc s0:` and `dcd ep2:`). The new
screen labels have run in the emulator only; the reset ran on the camera (`e05d34beaac25a29`): video came back after each reopen.

On the BACK page:

- **SHUTTER, the card as a USB disk** (`apx::usbdisk`): the program gives the card to the computer, and mounts it again
  when the computer ejects it or the cable is pulled. Eject before pulling: an unmount alone is not seen.
- **PRINT, webcam** (`apx::webcam`): 640 x 480 or 320 x 240 Motion JPEG (`apx::jpeg`) and the microphone (`apx::mic`). M changes lens, BACK leaves, as does pulling the cable.
  The screen shows the live picture, with a red dot while the computer receives it. UP and DOWN set the exposure (`apx::exposure`):
  the first press only shows the band, the next ones, while it shows, change the exposure.
  AUTO (the sensor's own, at most 50 ms), then fixed at 1, 2, 4, 8, 16, 33, 50 or 80 ms, a step a press, slowly on while held,
  stopping at both ends; UP out of AUTO goes to the first step longer than what the sensor is using. A band shows the exposure read
  from the sensor's registers, on that scale, with the camera's pictures a second, for 5 s in AUTO and 2 s otherwise. The choice
  is kept over a change of lens and over leaving the webcam. M says which lens for 2 s. The registers are as measured on a sister
  board with the same sensor; on this camera AUTO adjusts and a fixed exposure holds (owner, 2026-12-24, build
  `fb09ab6d5c0b88a2`); that the first press only shows the band has run in the emulator only.

While either runs the debug link of `tools/apxd.py` is gone; it comes back afterwards.

## The media test program

`make NAME=media` builds `build/media/media.elf` from [src/media.rs](src/media.rs), for `apx`'s JPEG, microphone and video (`avi`) modules (video has run in the emulator only).
It decodes the files of the card's `/IN` and writes what it made into `/OUT`.

| Key | Action |
|---|---|
| UP, DOWN | show the next or previous file of `/IN` |
| BACK | decode all of them to the screen and to the printer's page, results in `/OUT` (raw, for the checks); play the AVI files |
| SHUTTER | take a photo, save it in `/OUT` as JPEG at qualities 90, 60 and 30 |
| PRINT | print the file shown |
| M | record four seconds of sound, save them as `/OUT/MIC.WAV` |
| POWER, short | film two pieces of three seconds, `/VIDEO/MOV00001.AVI` and `MOV00002.AVI`, then play the first (SHUTTER pauses, BACK stops). Three seconds: back to the launcher, or off |

A file of `/IN` whose name ends in `.AVI` is played when UP or DOWN comes to it.

## Using the modules

```toml
apx = { path = "../apx", default-features = false, features = ["panic-handler", "global-allocator", "camera", "printer", "card", "flash"] }
```

```rust
let mut printer = Printer::init()?;                 // strobe low, pins checked; nothing heats or moves
let mut camera = Camera::take().unwrap();
camera.start(Lens::Front)?;
if let Some(picture) = camera.poll() {              // 320 x 240, NV21; the buffer goes back when `picture` is dropped
    board.display.present_live(&picture);           // turned and in step with the panel: no tearing
}
let photo = camera.take_photo()?;                   // 640 x 480; the capture is stopped until camera.resume()

let card = Card::mount()?;
let mut file = card.open_with("/NOTE.TXT", Mode::CreateNew)?;
writeln!(file, "hello")?;                           // core::fmt::Write
file.close()?;                                      // files borrow the card: no unmounting under them

let mut page = Page::take(200).unwrap();            // 384 dots x 200 lines, an embedded-graphics target in Gray8
Text::new("Hello", Point::new(10, 40), style).draw(&mut page)?;
printer.print(&page)?;                              // or page.photo(&photo)

let mut header = [0; 512];
Flash::open()?.read(0, &mut header)?;               // read only
```

The card, flash and USB modules need their C files linked; the [Makefile](Makefile) names them. What the modules enforce, so that programs need not know:

- **Printer and sensors share two pins** (PD13, PD15): a job is refused (`CameraRunning`) while the capture runs, and the sensors do not
  start if the head's supply reads on.
- **Nothing else may run while the head heats:** a job first waits for the screen, silences
  the speaker, lets the card finish its writes and empties the UART. A job blocks: about 20 ms a line by printer4's measurement.
- What stops a job: no paper, a hot head, wrong pins, 18 s with the supply on; a pulse is at most 120 units. photo-print's five seconds between
  jobs went on 2026-12-23 (owner: the stock firmware has no such wait), and so did its refusal of mostly black pages, left out of the port.
  Its count of 16 jobs per launch was the program's own and is not repeated. A panic drives the strobe low before anything else.
- **The program never writes the flash:** `apx` does not declare the erase and program functions. The SDK's drivers do answer commands of the USB
  debug link to erase and program the flash, write raw sectors and format the card, if a computer sends them.
- The card stays on one data line: the others are the printer's motor.

`apx::sound` is a feature (on by default) that images without sound, like this one, leave off.

## Build and check

```sh
make                      # build/devices.elf and, with the symbols, build/devices-linked.elf (Rust toolchain: ../toolchain)
./run_emu_checks.sh       # after make: it needs devices-linked.elf, which is not in Git; about 5 minutes; reports in emu-out/
```

The built image is in Git (`build/devices.elf`; build `6b31310be6450db2`, with the way back to the launcher and a screen that stays dark until its first picture, not yet run on the camera; it selects the sensor's register page 0 before reading its ID; `a79de60e0cd82cd1`, which ran on the camera, until the change of file format of 2026-12-24). Results of 2026-12-23, **in the
emulator**, 16 runs with photo-print's checks (since that evening `run_emu_checks.sh` plays three longer sessions instead, without the found-high pins):

| What | Result |
|---|---|
| Text page, twice; photo from each lens; photo printed after one was saved | every head pass equals the page's bytes; photo-print's figures (32,768 pulses for 512 lines, longest 120 units); the second page, asked for soon after the first, printed at once |
| Print asked for while the live picture runs | refused, `CameraRunning` |
| No paper; paper out after 80 lines; head hot at the start; head hot after 80 lines | `NoPaper`, `NoPaper`, `TooHot`, `TooHot`, supply off each time |
| Head supply found on; a motor line found high | sensors and printer not touched, or printer not used |
| Flash | all 2 MiB have the CRC of `dumps/stock-flash.bin`, in every run |
| Card | a file read whole; photos saved as `IMG0001`, `IMG0002`, and `IMG0042` beside an existing `IMG0041`; read back by a FAT32 reader of the check's own: every pixel right, the other files unchanged, no lost cluster |
| No card; an unformatted card | said so; the unformatted card left untouched |

![live picture](shots/live.png) ![the text page as the emulator draws the paper](shots/page-paper.png)

One thing the runs found: turning a live picture takes 13 ms without a poll, and a reading of the key ladder is given up after 5, so key
presses could be missed for seconds. `present_live` now reads the ladder to the end before and after.

The demo, Pocket Dimensional 1000 and preview-rs were rebuilt before and after this change with the same build number: the last two are
byte for byte the same; the demo's code moved by four bytes and its four scripted sessions give the same screenshots and sound. Their
images in Git are unchanged.

**On the camera** (2026-12-23): live view, saving to the card and printing all worked; the whole flash was read correctly
(its settings sector has changed since `dumps/stock-flash.bin`, so the CRC is another one). Figures below, test R1. That was build
`f46c853cb2aa6f7b`; build `13632965db83fa78`, without the wait between jobs, ran on the camera the same day (owner: printing worked fine). Build
`ef3c1ac2a99b3948`, adds the dark screen at power-off, sensor selector 0 for a start from the flash, and the sensor code in Rust instead of C (same
register writes in the emulator). It ran on the camera on 2026-12-23, launched over USB: two photos saved to the card (1.1 and 1.6 s), the lens
changed, a print before and one after, each 512 lines + 80 fed, longest pulse 120; no sensor error in the log; owner: all worked.
Build `9004c21fe10af25f`, with the printer in Rust, printed a photo and the text page on the camera the same day (owner: both fine). `85ff61510ab8a4ed` also sets the
printer's pins up for a start from the flash. The one in Git now, `a79de60e0cd82cd1`, also puts the UART on no pin and accepts any flash chip ID. Those changes have
only run in the emulator.

## Test R1, the first run on the camera (build `f46c853cb2aa6f7b`)

Steps for R1 (RAM only; the flash is only read; **SHUTTER adds files to the card**, in `/PHOTOS`, so use the 2 GB card whose contents are
backed up; paper in the camera, battery charged):

1. Camera on with the card, plugged in, the broker running. `.venv/bin/python tools/ramlaunch.py rust-sdk/devices/build/devices.elf`.
   After a second or two the front lens's live picture shows, with a line of help at the bottom. Is it upright, in natural colours, free of tearing?
2. `.venv/bin/python tools/apxd.py logs`: expect `printer Ok("ready")` and `flash 5e4015 ... crc 7a82267d` (the CRC of `dumps/stock-flash.bin`;
   another value means the flash was read wrongly, or has changed since the dump).
3. BACK: the screen lists the flash and the card's files. BACK again: the live picture returns.
4. SHUTTER: "SAVING...", then `/PHOTOS/IMG0001.BMP`. Then M (the other lens) and SHUTTER again.
5. DOWN: the paper moves 80 lines, nothing is heated. If it does not, stop here.
6. UP: a framed text page with sixteen greys. Is the text readable, not mirrored? At any smell or smoke: POWER held 3 s once the job ends, unplug, and do not go on.
7. PRINT: a photo.
8. `tools/apxd.py logs` again and keep it in `logs/` (it has the saving time and each job's pulses and temperatures).
9. POWER held 3 s: off. Then look at the two BMP files on a computer, and that the card's other files are intact.

**R1 result** (2026-12-23, launched at 10:35, logs `logs/devices-r1-20261223-*.log`, not in Git). Owner, asked about each of steps 1 and 3 to 7:
"all steps done, everything worked". From the image's log:

- `printer Ok("ready")`; the driver refused to print over the live picture (`CameraRunning`), as in the emulator.
- Photos saved to the card while the camera is in use: `IMG0001.BMP` in 1775 ms, `IMG0002.BMP` (other lens) in 1341 ms.
- Photo print: 512 lines, 32768 pulses, longest 120 units, supply on 12.97 s, thermistor 846 at the start, 742 lowest.
- Text page: 220 lines, 14080 pulses, longest 119, supply on 5.42 s, thermistor 780, lowest 767. Feed alone: 80 lines, no pulse, 1.07 s.
- One DOWN was refused, `Resting { ms: 974 }`: that is `REST_MS` (5 s) in `rust-sdk/apx/src/printer.rs`, a rule of ours; per the owner the stock
  firmware does not wait between prints. Removed the same day (build `13632965db83fa78`; launched on the camera
  at 10:51, owner: the printer test, pages one right after the other, worked fine; the log kept only two feeds, both normal).
- **Flash CRC `9f7ae883`, not the `7a82267d` of the dump: the flash had changed, and the image read it right.** A new read-only dump the same day
  (`tools/camdump.py`, 10:43, two identical passes, kept out of Git) has that very CRC. It differs from `dumps/stock-flash.bin` in two bytes, both
  in the stock firmware's settings sector: `0x1f8090` `16` -> `15` and `0x1f81fc` `ec` -> `eb`. The second looks like the sector's checksum (it moved by
  the same amount; inferred). Which setting the first is, is not known. The expected CRC in step 2 therefore holds only for unchanged settings.
- POWER held 3 s: the camera goes off when the key is released (owner), as coded (`wait_for_power_release` in the SDK's `power.c`).
- The two BMP files open on the Mac: 640x480, upright, natural colours, one from each lens. Compared by name, size and date, the card's other files
  are unchanged except `VIDEO.LST` (same size, new date; probably the stock firmware at start-up) and macOS's own index files.

**PA7 test** (2026-12-23, build `a79de60e0cd82cd1`, log `logs/devices-pa7-20261223-a79de60e.log`, not in Git): the UART log on no pin. Owner: "all steps done,
everything worked" (blue LED off with the live picture and after a print; two text pages; refused without paper). Read over USB:

- UART: 2418 bytes sent, `timeouts` 0, nothing dropped: the transmitter finishes without a pin. Selector `8340` = `00100000` (TX on no pin).
- PA7 an output, low, while idle. After "no paper" an output, high: it keeps the sensor's last reading.
- Without paper, four jobs refused (`NoPaper`): no line fed, no pulse.
- First printing seen here with the printer code in Rust: two pages of 220 lines, 14080 pulses, longest 119, supply on 5.26 s, thermistor lowest 749.
