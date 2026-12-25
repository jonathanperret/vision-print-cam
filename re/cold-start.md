# Starting with no stock firmware before us

2026-12-24, **in the emulator only**; nothing was written to a flash and no camera was used. The question: what do our programs inherit from the
stock firmware when they are started from RAM, and miss when they are the first thing that runs?

## How it was compared

- `vpcemu --wtrace` lists every register write. The stock boot (5 s) gives three states: what the BootROM and the bootstrap leave when the
  application is entered (0.06 s), and what the stock firmware has set by its menu.
- [mkcoldboot.py](../emu/tools/mkcoldboot.py) makes a **test** flash image: the stock header and bootstrap, then one of our programs, moved into
  place by a small copier. Not the image for a camera: that is [flash-replacement.md](flash-replacement.md).
- The camera application was run from that image and from RAM with the stock state, with the same keys (photo, photo printed, film with sound),
  and the registers compared at four moments. The first run also had all clock gates closed and noise in both RAMs.
- Checked at each change by `rust-sdk/jt5295/run_cold_checks.sh` (suite `cold`).

## What was missing, and is now set

`rust-sdk/jt5295/src/cold.rs`, called by the start of every program (`rt.rs`), with the values and the order of the stock firmware. From RAM it finds
everything done and writes nothing. Supplies and chip are looked at apart: a watchdog reset leaves the power chip's supplies on.

| What | Stock firmware | Without it |
|---|---|---|
| Power chip: `40` = 06 then bit 4, `42` = e0, `44` = 00, `58` bit 3, `5a` = 08, `54` = 01 then bit 5 | `0x0202ad48`, `0x0202af3c`, `0x0202a964`, `0x0202b130` | the camera goes off when POWER is let go; sensors dead |
| SPR `8868`: bit 15 (reference), field 13..14 = 2, 40 ms, selector 0 at code 16 (low six bits `30`) | `0x02027aa8`..`0x02027ae8` | sensors dead |
| Clock gates `8840` bits 17, 26, 27, 31 opened | `0x02027af4`..`0x02027b18` | not known; the drivers open the ones they are known to need |
| SPR `886c` bits 0..4, 11..13: the microphone's analog stage, never switched off | `0x0202c5d8` | not known: sound is played with it on after a RAM start |
| Pins: PA9 (strobe) low, then PB6 (head supply) low; PA7 (blue LED) and PB0 (lamp) low | sets PA9 high; the others at their drivers' opening | they would keep their reset state |

**Julien Dorra** started a program of their own from the flash of a real 211646 and found selector 0 to be the one difference that mattered to them:
low six bits of `8868` to `30`, then 525 ms before the first word to a sensor ([issue 1](https://github.com/juliendorra/pocket-dimensional-1000/issues/1);
the least that works is not known). Same value here. The stock firmware speaks to a sensor 2.05 s after switching selector 0 on, busy with other
things: no delay of its own to copy. `cold::sensors_ready` waits for what is left of the 525 ms, at the first use of a sensor, after a cold start only.

## What was in doubt, and is right

- **The clock**: the bootstrap leaves PLL1 at 144 MHz, `9800` = `701` and `9808` = `3fff`: one of the states `clock::start` accepts. No endless restart.
- **The stack**: ours is our own. For the USB loader, see below.

## To the USB loader after a start from the flash

Seen on the camera (2026-12-25, twice, our application started from the flash, `tools/ramlaunch.py`): nothing on USB for six seconds, then a
restart from the flash; the loader never answered. From RAM the same hand-over works.

- The BootROM's stack is in the on-chip RAM (`0x4f6c` at reset, `0x104864`), with its variables from `0x4f74`. A program started over USB is
  entered with that stack and gives it back.
- The stock bootstrap copies the 256-byte page of that stack to on-chip RAM `0x1e6c` (first word: the pointer; bootstrap `0x340`, flash
  `0x540`), takes its own at `0x023ffffc`, in the RAM chip, and when the application returns puts the page back and returns to the ROM on
  the ROM's stack (`0x384`). That is how the stock firmware reaches the loader after command `0xDA`: it returns.
- Our programs jump to the loader's entry instead, and gave it the stack they were entered with: after a start from the flash, the
  bootstrap's. The loader begins by switching the clock away from PLL1 and back, with the counts of its waits kept in words of its stack
  (`0x1044d8`, called from `0x104604`), and the RAM chip does not answer while the clock changes (`clock.rs`). **Read in the ROM; that this is what
  stopped it is inferred, not seen.**
- **Seen on the camera, 2026-12-25**: with the correction below, the application in the flash (`532abc7204576650`) reaches the loader, which answers in 1.09 s.
- `end::to_loader` now takes the BootROM's stack back as the bootstrap would (`rom_stack`), when the one it was entered with is not in the
  on-chip RAM; `0x4f6c` if the copy is not there. The former C SDK did the same on two sibling cameras (`re/soc/spi-boot-recovery.md`).
- The emulator runs the loader the same with either stack, since its RAM always answers: it now says where the loader's stack is when the
  loader is entered, and the suite `cold` (`leave`) fails on one outside the on-chip RAM. Not modelled: the RAM chip during a clock change,
  a computer talking to the loader.
- The flash's starter (`rust-sdk/flashboot`: BACK held, or a bad program) uses the same function, and so has the fault until it is built
  again and written. With M held it enters the stock firmware with the loader's entry as return address and a stack in the RAM chip: `0xDA`
  from there should fail the same way (inferred).
- **The battery's calibration word** (`1fec`) is written by the bootstrap: a level is read after a cold start. The bootstrap also sets bits 16..20 of
  `8868`, from what is in the on-chip RAM or from the chip itself: a trim, not looked into.
- **POWER still held from switching on** does not count for the 3 s that switch off: the key must have been up once (`apx/src/hold.rs`).
- **The clock chip** keeps its count and the `RTC` marker through a power-off. On a camera that never had them the clock is "not set" until it is set.
- PA10 (the flash's select) and the flash's clock bits (`8850`) differ until the flash driver is used, which sets them itself.

## Switched on by the clock's alarm

The alarm of the power chip's clock turns the camera on (seen on the camera, `rust-sdk/waketimer` on the branch `check/wake-timer`). No finger is on
POWER then, and the stock firmware secures the supplies as its very first act, 0.1 ms after it is entered. Ours did it after 72 ms (stack painted and
variables cleared with the caches off); it is now the first thing `rt_start` does, 0.04 ms after the entry. How long the camera would wait is not known.

The bits `21` of register `58` that arm the alarm are left as found, and so is the marker `RTCA`. Switching the supplies on clears the pending bit
(SPR `88e4` = 7, as the stock firmware does): `cold::alarm_at_start()` keeps what it was. Whether it is still set after such a start is not known, so an
alarm clock should also compare the time with the alarm's. Emulator: `--alarm-wake`.

## Switched on by the USB cable, and switched off with it in

Read in the stock firmware on 2026-12-25, not tried on the camera.

- **Start.** The stock firmware secures the supplies first (`0x02036398`, `0x0202af3c`), whatever woke it. It then notes what did: with PE15 low and
  the cable in (bit 21 of SPR `88e0`), byte `0x02083d24` is 1, else 0. It switches off again only if the battery is low (3.3 V) or cannot be read
  **and** no cable is in (`0x020001c4`). PE15 looks like the POWER key's own line, high while it is pressed (**inferred** from this and from the
  switch-off, which waits for it to go low); we still leave it alone.
- **While it runs**, `0x0200c9e0` watches that bit 21 and tells the application of a change of cable. No switch-on is there: a
  camera that is off is switched on by its power chip.
- **Switch-off**, `0x0200c7b4`: light off, devices closed, then `54` bit 5 cleared, `44` = `10`, `42` = `e0`, `40` = `02` (`0x0200c828` to
  `0x0200c83c`), then an endless wait. `pm::cut` writes the same. The stock watchdog, on since the start (7.3 s) and fed by other code, is not stopped:
  if the supply stays because of the cable, the camera should start again some seconds later (**inferred**).
- **Ours** needs no key at the start either: the starter and `cold.rs` secure the supplies at once, so plugging the cable in should already switch
  on a camera that is really off. The difference was after a switch-off with the cable in: we stop the watchdog, so a camera whose supply
  stays waited for ever, and neither POWER nor the cable brought it back while it had power. Since 2026-12-25 `pm::cut` restarts it when the cable
  has been out for half a second and comes back, or when POWER is pressed after having been let go; never because the cable is there. When
  the cable goes it also cuts the supply once more.

Emulator: `--cable T,T,...`, runs `dark`, `dark-key`, `dark-plug` of the suite `cold`. That the supply stays with the cable in, and that the keys
and bit 21 can still be read then, is **invented** there: only the camera can tell. Steps in [CAMERA-TESTS.md](../CAMERA-TESTS.md).

## Left as they are

- **PE15**: the stock firmware makes it an input; we do not touch it, so after a cold start it keeps its reset state. Its role is still unknown.
- `kernel::restart` and `end::reboot` restart whatever is in the flash: with our application there, that is our application.

## What the emulator cannot tell

- What registers hold at power-on: it starts them at 0. `--spr A=V` gives another value; the gates were tried closed.
- Whether a supply needs time, but for the sensors': a sensor asked less than 500 ms after selector 0 comes on does not answer (invented).
- Everything analog: the sound's level, the reference, the head.

So the first start on a camera must look at: POWER let go at once (it stays on), both lenses, sound played before any recording, the battery's level.
