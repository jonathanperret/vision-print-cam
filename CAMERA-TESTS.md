# Tests to run on the camera

What only the real camera can answer, and is still open. Results, and the tests already done or dropped: [docs/history/camera-tests.md](docs/history/camera-tests.md).

## Before a test

- The rules of [docs/agents/camera.md](docs/agents/camera.md) hold: unmount the card before every USB session, no flash write without the owner's go-ahead. Everything here runs from RAM.
- Do not enable interrupts while the print head supply (PB6) is on: anything that delays the end of a strobe lengthens the heating.
- When a test is done, take it out of this file and put its result, with date, build and log name, in the history of the folder it is about (`docs/history/`), or in `re/` for the hardware.

## Open

- **C8, the vendor's own opcodes** (background: `re/cpu.md`): only if they are ever needed.

What is not known about the chip and the camera: [docs/hardware/open-questions.md](docs/hardware/open-questions.md).

## When something goes wrong

### USB: a timeout or an overflow at the first command

Unmount the card (`diskutil unmountDisk`) and try again: the computer may still be reading it. If the unmount is refused, the computer is indexing the card; retry a little later.
A power cycle or a new broker has not been shown to help. The cause is not proven.

### Black screen

If the camera leaves USB and its screen stays black, press the **reset button in its small hole** first. Replugging, holding POWER for 15 s and another cable did not help.
Do the same if a camera with its card in shows up as `1908:3282` (no usable card) when it is switched on with the cable already in. Likely, not proven: the PMIC keeps a bad state for as
long as the battery or USB feeds it ([research/spi-boot-recovery.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/spi-boot-recovery.md)).
