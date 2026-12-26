# Tests to run on the camera

What only the real camera can answer, how to try it, and what to do when something goes wrong. Earlier tests and their results: [docs/history/camera-tests.md](docs/history/camera-tests.md).

## Before a test

- The rules of [AGENTS.md](AGENTS.md) hold: claim the camera, unmount its card before every USB session, no flash write without the owner's go-ahead. Everything here runs from RAM.
- Do not enable interrupts while the print head supply (PB6) is on: anything that delays the end of a strobe lengthens the heating.
- When a test is done, take it out of this file and put its result, with date, build and log name, in the history of the folder it is about (`docs/history/`), or in `re/` for the hardware.

## Open tests

None. Those closed without a result are in the [history](docs/history/camera-tests.md), "Closed without a result", to take up again if one is needed.

## When something goes wrong

### USB: a timeout or an overflow at the first command

Unmount the card (`diskutil unmountDisk`) and try again: the computer may still be reading it. If the unmount is refused, the computer is indexing the card; retry a little later.
A power cycle or a new broker has not been shown to help. The cause is not proven.

### Black screen

If the camera leaves USB and its screen stays black, press the **reset button in its small hole** first. Replugging, holding POWER for 15 s and another cable did not help.
Do the same if a camera with its card in shows up as `1908:3282` (no usable card) when it is switched on with the cable already in. Likely, not proven: the power chip keeps a bad state for as
long as the battery or USB feeds it (`re/soc/spi-boot-recovery.md`).

### The webcam's picture freezes for good

Its USB endpoint probably has to be reset when it stays silent, which our driver does not do.
