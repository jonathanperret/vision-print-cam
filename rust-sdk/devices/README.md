# devices: sensors, printer, memory card and flash from Rust

An example program, and the checks, for four modules of [`apx`](../apx): `camera`, `printer`, `card`, `flash`. It runs on the camera and in the emulator.

| Key | Action |
|---|---|
| SHUTTER | take a 640 x 480 photo and save it on the card as `/PHOTOS/IMG0001.BMP`, then the next free number |
| PRINT | take a photo and print it |
| UP | print a line of text, 2.5 mm of paper |
| DOWN | move the paper on, 80 lines |
| M | the other lens |
| BACK | what the flash and the card hold; on that page SHUTTER is the USB disk and PRINT the webcam |
| POWER held 1 s | back to the camera application if it started the program, or else off: the screen goes dark at 1 s, the rest happens when the key is let go |

Only SHUTTER writes to the card: a new file, and the directory the first time. Nothing can write the flash.

## USB

On the BACK page:

- **SHUTTER, the card as a USB disk** (`apx::usbdisk`): the program gives the card to the computer, and mounts it again
  when the computer ejects it or the cable is pulled. Eject before pulling: an unmount alone is not seen.
- **PRINT, webcam** (`apx::webcam`): 640 x 480 or 320 x 240 Motion JPEG (`apx::jpeg`) and the microphone (`apx::mic`). M changes lens, BACK leaves, as does pulling the cable.
  The screen shows the live picture, with a red dot while the computer receives it. UP and DOWN set the exposure (`apx::exposure`):
  the first press only shows the band, the next ones, while it shows, change the exposure.
  AUTO (the sensor's own, at most 50 ms), then fixed at 1, 2, 4, 8, 16, 33, 50 or 80 ms, a step a press, slowly on while held,
  stopping at both ends; UP out of AUTO goes to the first step longer than what the sensor is using. A band shows the exposure read
  from the sensor's registers, on that scale, with the camera's pictures a second, for 5 s in AUTO and 2 s otherwise. The choice
  is kept over a change of lens and over leaving the webcam. M says which lens for 2 s. 

While either runs the debug link of `cargo vpc apxd` is gone; it comes back afterwards.

## The media test program

`cargo build` also makes `build/media.elf` from [src/media.rs](src/media.rs), for `apx`'s JPEG, microphone and video (`avi`) modules .
It decodes the files of the card's `/IN` and writes what it made into `/OUT`.

| Key | Action |
|---|---|
| UP, DOWN | show the next or previous file of `/IN` |
| BACK | decode all of them to the screen and to the printer's page, results in `/OUT` (raw, for the checks); play the AVI files |
| SHUTTER | take a photo, save it in `/OUT` as JPEG at qualities 90, 60 and 30 |
| PRINT | print the file shown |
| M | record four seconds of sound, save them as `/OUT/MIC.WAV` |
| POWER, short | film two pieces of three seconds, `/VIDEO/MOV00001.AVI` and `MOV00002.AVI`, then play the first (SHUTTER pauses, BACK stops). Held one second: back to the camera application, or off |

A file of `/IN` whose name ends in `.AVI` is played when UP or DOWN comes to it.

## The drivers' test program

`build/drivers.elf`, from [src/drivers.rs](src/drivers.rs), tries the drivers of `jt5295` harder than a program does, without a key: the memory routines, the screen, the speaker, and the card's
sectors, read and written at random. It overwrites the card's last 512 sectors: it is for the emulator.

## The printed lines' test program

`build/rows.elf`, from [src/rows.rs](src/rows.rs), prints lines that it makes one by one (`Printer::print_rows`, feature
`print-rows`), as a program should not: each a third of a second late, for a head that gets hot, one that never ends. For the
emulator.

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

What the modules enforce, so that programs need not know:

- **Printer and sensors share two pins** (PD13, PD15): a job is refused (`CameraRunning`) while the capture runs, and the sensors do not
  start if the head's supply reads on.
- **Nothing else may run while the head heats:** a job first waits for the screen, silences
  the speaker, lets the card finish its writes and empties the UART. A job blocks: about 20 ms a line by printer4's measurement.
- What stops a job: no paper, a hot head, wrong pins, 18 s with the supply on; a pulse is at most 120 units. A panic drives the strobe low before anything else.
- **The program never writes the flash:** `apx` does not declare the erase and program functions.
- The card stays on one data line: the others are the printer's motor.

`apx::sound` is a feature (on by default) that images without sound, like this one, leave off.

## Build and check

```sh
cargo build               # build/devices.elf and, with the symbols, build/devices-linked.elf; build/media.elf; build/drivers.elf
./run_emu_checks.sh       # after that: it needs devices-linked.elf, which is not in Git; about a minute; reports in emu-out/
```

![live picture](shots/live.png) ![the text page as the emulator draws the paper](shots/page-paper.png)

What was tried and measured, with dates and builds: [history](../../docs/history/devices.md).
