# devices: sensors, printer, memory card and flash from Rust

An example program, and the checks, for the four modules added to [`apx`](../apx) on 2026-12-23: `camera`, `printer`, `card`, `flash`.
It ran on the camera on 2026-12-23 (below). Underneath are: for the sensors, Rust ports of photo-print's C files, first run in
`preview-rs` (on the camera in `devices` since build `ef3c1ac2a99b3948`, below); for the printer, a Rust port too (`apx/src/printhead.rs`, `photo.rs`); the SDK's
one-bit card driver (`sdboot/`); and the flash set-up, which writes the same registers with the same values in the same order as the reader
`tools/camdump.py` used to dump this camera's flash (compared line by line with `tools/flash-reader/flstub.py`, 2026-12-23).

| Key | Action |
|---|---|
| SHUTTER | take a 640 x 480 photo and save it on the card as `/PHOTOS/IMG0001.BMP`, then the next free number |
| PRINT | take a photo and print it |
| UP | print a page of text and greys |
| DOWN | move the paper on, 80 lines |
| M | the other lens |
| BACK | what the flash and the card hold |
| POWER held 3 s | off: the screen goes dark at 3 s, the camera switches off when the key is let go |

Only SHUTTER writes to the card: a new file, and the directory the first time. Nothing can write the flash.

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

The card and flash modules need their C files linked; the [Makefile](Makefile) names them. What the modules enforce, so that programs need not know:

- **Printer and sensors share two pins** (PD13, PD15): a job is refused (`CameraRunning`) while the capture runs, and the sensors do not
  start if the head's supply reads on.
- **Nothing else may run while the head heats:** a job first waits for the screen, silences
  the speaker, lets the card finish its writes and empties the UART. A job blocks: about 20 ms a line by printer4's measurement.
- What stops a job: no paper, a hot head, wrong pins, 18 s with the supply on; a pulse is at most 120 units. photo-print's five seconds between
  jobs went on 2026-12-23 (owner: the stock firmware has no such wait), and so did its refusal of mostly black pages, left out of the port.
  Its count of 16 jobs per launch was the program's own and is not repeated. A panic drives the strobe low before anything else.
- **The flash cannot be written:** the erase and program functions are not declared. The SDK's drivers also answer commands of the USB
  debug link (erase and program the flash, write raw sectors, format the card); the Makefile renames those entry points so the linker drops
  them, and fails if any of that code is in the image. (Without the renaming it is, and the build does fail: tried.)
- The card stays on one data line: the others are the printer's motor.

`apx::sound` is a feature (on by default) that images without sound, like this one, leave off.

## Build and check

```sh
make                      # build/devices.elf, build/DEVICES.APX (Rust toolchain: ../toolchain)
./run_emu_checks.sh       # about 5 minutes; reports in emu-out/
```

The built image is in Git (`build/DEVICES.APX`, `build/devices.elf`; build `684859fa15ebccfc`, made on the Mac). Results of 2026-12-23, **in the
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
| Register writes, in the runs and in the disassembly | the flash and card drivers change only the bits listed in `tools/p5check.py`; everything else as photo-print's rules allow; nothing but photo-print's code writes while the head's supply is on |

![live picture](shots/live.png) ![the text page as the emulator draws the paper](shots/page-paper.png)

One thing the runs found: turning a live picture takes 13 ms without a poll, and a reading of the key ladder is given up after 5, so key
presses could be missed for seconds. `present_live` now reads the ladder to the end before and after.

The demo, Pocket Dimensional 1000 and preview-rs were rebuilt before and after this change with the same build number: the last two are
byte for byte the same; the demo's code moved by four bytes and its four scripted sessions give the same screenshots and sound. Their
images in Git are unchanged.

**On the camera** (2026-12-23): live view, saving to the card and printing all worked; the whole flash was read correctly
(its settings sector has changed since `dumps/stock-flash.bin`, so the CRC is another one). Figures in `../../CAMERA-TESTS.md`, R1. That was build
`f46c853cb2aa6f7b`; build `13632965db83fa78`, without the wait between jobs, ran on the camera the same day (owner: printing worked fine). Build
`ef3c1ac2a99b3948`, adds the dark screen at power-off, sensor selector 0 for a start from the flash, and the sensor code in Rust instead of C (same
register writes in the emulator). It ran on the camera on 2026-12-23, launched over USB: two photos saved to the card (1.1 and 1.6 s), the lens
changed, a print before and one after, each 512 lines + 80 fed, longest pulse 120; no sensor error in the log; owner: all worked.
Build `9004c21fe10af25f`, with the printer in Rust, printed a photo and the text page on the camera the same day (owner: both fine). `85ff61510ab8a4ed` also sets the
printer's pins up for a start from the flash. The one in Git now, `684859fa15ebccfc`, also puts the UART on no pin and accepts any flash chip ID. Those changes have
only run in the emulator.
