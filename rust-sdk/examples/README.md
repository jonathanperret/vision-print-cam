# Examples of the library

One short program for each thing [`apx`](../apx) does, written as an application is: with `apx` alone, and nothing `unsafe` but the name of `main`.

| Program | What it shows | Features of `apx` |
|---|---|---|
| [screen](src/screen.rs) | colours, text, shapes, a picture that moves | |
| [keys](src/keys.rs) | presses and releases; several keys held together | `card`, for this camera's calibration |
| [sound](src/sound.rs) | a note, a melody, a sound as long as a key is held, the volume | `sound`, there by default |
| [photo](src/photo.rs) | the live picture, a photo saved as JPEG on the card, the two lenses | `camera`, `jpeg`, `card` |
| [print](src/print.rs) | a page of text and greys, printed | `printer` |
| [files](src/files.rs) | the card: folders, adding to a file, reading, listing | `card` |
| [webcam](src/webcam.rs) | a computer's webcam, with sound | `webcam`, `jpeg`, `mic` |
| [webcam-disk](src/webcam-disk.rs) | a webcam and a read-only disk of the card at once; the sensor on only while the computer looks | `webcam`, `livedisk`, `card`, `jpeg`, `mic` |
| [faster](src/faster.rs) | the CPU at 192 MHz in place of 144, until the program ends (not for a program that prints) | |

```sh
cargo vpc run screen --shot 3:screen.png      # in the emulator
cargo vpc run screen --camera                 # on the camera
```

To start a program of your own from one, make a folder beside this one with a `Cargo.toml` like [this one](Cargo.toml): one `[[bin]]`, and only the features the table names.
[../example](../example) is a program on the drivers alone, without `apx`. Longer ones: [devices](../devices) uses them all together, and the games are whole applications.

`cargo vpc build` builds them with all the other programs, and `./run_emu_checks.sh` starts each for a few seconds in the emulator and looks at what comes of it
(suite `sdk-examples` of [tools/checks.sh](../../tools/checks.sh)): a change of the library that breaks one is seen by the checks. They have not run on the camera.
