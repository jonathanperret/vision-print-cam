# The stock video player: an unchecked length runs our own code

2026-12-23, cloud session. Built on `video-parser.md` finding 1 (the first-frame length is read from the file and copied into a
`0x80000` buffer at `0x02151e00` with no bound). This note turns that overflow into **our own OpenRISC code running in RAM**: a
single crafted AVI, played in the stock Play Back page, redirects a saved return address and runs code of ours. In `emu` that code
paints six grey bands the stock firmware never produces; **on the camera a minimal build ran and held the CPU, and a whole image of
ours booted** (2026-12-23, below).

> **Confirmed on the camera (owner, 2026-12-23): our code runs.** A watchdog-safe minimal build (`mkcodelaunch.py --marker`), on the
> card as `MOV00001.AVI`, froze the Play Back menu for a minute or two **without rebooting** — recovery needed the reset button. That
> is our own code running in RAM from a single file: the redirect lands and our code holds the CPU (see **On the camera** below). The
> three RAM constants (below) transfer from the emulator unchanged. And it can **drive hardware**: `mkcodelaunch.py --lamp` called the
> stock GPIO routines and **lit the lamp** on the camera while staying frozen. Strongest of all, it can **launch a whole image of
> ours**: a crafted AVI (`mkcodelaunch.py` with the program's file) **booted the full Rust `demo` on the camera** — its menu drew and the keys worked,
> flawlessly (owner, 2026-12-23) — which also **solves the screen**, since our own images run the real LCD path. The one
> hardware-specific need is normalising the clock timer in a write-poll loop (below). Power off at the
> first unexpected behaviour.

Reproduce: `video/run_codelaunch_check.sh OUTDIR` (needs `emu/target/release/vpcemu`, or `B=path`; no Pillow; a few seconds).
It builds the AVI with `tools/mkcodelaunch.py`, boots the stock firmware to Play Back, plays the file, and checks that our code ran
(no exceptions, the marker `0xdeadbeef` at `0x023a0000`, and the six bands dark→light in the screenshot). `mkcodelaunch.py OUT.avi`
writes the file on its own; `--marker` builds the minimal version (write the marker, feed the watchdog, spin) and `--lamp` builds one
that lights the lamp (PB0) through the stock GPIO helpers instead of the screen draw. All three keep the camera's watchdog fed.
One script does everything (`mkcodelaunch.py`): give it a program (`NAME.elf`) and it launches that whole image instead of a small build
(see **Launching one of our own images**), and `--on-play` fires on play instead of on page open (see **Triggering on play**).

`video/MOV00001.AVI` is the committed sample (deterministic): it starts **the camera application** (`rust-sdk/camera-app`), whose
Applications page starts the programs of the card's `APPS` folder; for these to come back to it, the card needs it as `APPS/camera.elf` too. Built by `mkcodelaunch.py MOV00001.AVI rust-sdk/camera-app/build/camera.elf --on-play`. Copy it to `VIDEO/MOV00001.AVI`, open
Play Back, **play the clip**. This ran on the camera (owner, 2026-12-24), before the preview's chunk was aligned (below). With
it aligned, the preview is clean and the program starts (then our launcher, since removed), both on the camera (owner, 2026-12-24). The first sample, which started the Rust `demo`, ran on the camera too.
A program of ours starts at `0x02000000`, which the clip does not reach (it fills from `0x02151e08` on) and where the stock firmware still runs while it reads the clip. Such a
program travels at `0x02160000`, and the stub, with the interrupts masked, copies it into place, clears its variables, writes the caches back and enters it with r7 = 0. This has run in `emu` only.

## The primitive

`video-parser.md` finding 1: the player (`0x02043eb4`) asks for the first frame's length (`0x020440b0..0x020440c0`, from the index)
and reads *length + 8* bytes into `0x02151e00` through `0x02060228` → `0x02063a34`, which clips only to the bytes left in the file.
A frame sized to `0x02400000 - 0x02151e00` (`0x2ae200` = 2810368 bytes = exactly 5489 sectors of 512, a whole number so the
sector-by-sector copy below has no ragged tail) fills the buffer, the free heap above it, and the **stack** near the end of RAM, where
the player's call chain has its saved return registers. The whole file data lands at `0x02151e08` (buffer + 8); the redirect fires long
before the copy would reach `0x02400000`, so the few bytes past the end never arrive.

The chain of calls during the frame read, with the place where each keeps its return address (page open, frame 0; stack captured in `emu`
in the middle of the read):

| Function | Return address kept at | Value |
|---|---|---|
| `0x02060228` reader wrapper | `0x023fff14` | `020440c4`, in the player |
| `0x02063a34` file read, block loop | `0x023fff04` | `02060280` |
| `0x020609e8` disk read | `0x023ffed0` | `02063bc0` |
| `0x02036e18` several sectors | `0x023ffec8` | `02060a10` |
| `0x02036500` one sector | `0x023ffeb4` | `02036e58` |
| `0x02066158` memcpy | in r9, not saved | its saved stack pointer is at `0x023ffe8c` |

The destination is not aligned to 16 bytes, so `0x02036500` reads each 512-byte sector into `0x02081470`, then copies it into place with
memcpy. The copy that matters lands on `0x023ffcbc..0x023ffebb`, over the frames of memcpy and of `0x02036500` themselves:

1. memcpy reloads its stack pointer from `0x023ffe8c`. The right value is `023ffe94`; the file's filler gives `023ffe8c`, 8 too low. Its
   return address is still in r9, so it returns normally.
2. `0x02036500` reads its return address 32 bytes above the stack pointer: at `0x023ffeac` instead of `0x023ffeb4`. The file has the address
   of our code there, and the `l.jr r9` at `0x020366e8` jumps to it.

So `0x023ffeac` is not a return slot in the intact stack: it holds a saved register (`02083228`). **The read never finishes**: 324 bytes are
still to come, and none of the functions above `0x02036500` returns. (Corrected on 2026-12-23; this note used to place the jump in the
player's or the block loop's return.)

## Three obstacles, and the fixes

1. **The filler must be usable as a stack pointer.** With one constant everywhere, the return fails with a bus error at `0x020366cc`, then
   the fault handler at `0x00001c2c` loops for ever. That address is in the epilogue of `0x02036500`, just after it reloads r1: the stack
   pointer that memcpy took from the file leads it to a word that is no address.
   *Fix:* fill the overflow with **zeros** and set just two words: the stack-pointer word (`0x023ffe8c` on page open, `0x023ffef4` on play)
   to its own address, so the reload gives a valid pointer 8 below the right one, and the word read as the return address (`0x023ffeac` /
   `0x023fff14`, `SP_OFFSET = 0x20` higher) to the address of our code. Nothing else need be a pointer.
   *Checked in `emu`:* `run_codelaunch_check.sh` runs our code with no exception on both paths with this zero fill. Any constant filler does
   once the two words are right — the letter A everywhere gives the same, as does the right stack pointer (`[0x023ffe8c] = 023ffe94` and
   `[0x023ffeb4] = CODE_ADDR`). A **self-addressing pattern** (each word its own address, "cookie") was the earlier form and is what ran on
   the camera; it makes *every* reloaded word a valid pointer, where the zero fill covers only the one that matters. The zero fill then ran
on the camera too (owner, 2026-12-24): the `demo` launched from the zero-filled, 512-aligned clip and its keys worked. (This note used to say
   the pattern keeps the card interrupt's handler alive. The trace shows no interrupt between the last copy and the fault: the last one is
   9 ms earlier.)

2. **Code at the frame start corrupts the decoder.** Placing the code at `0x02151e08` (the frame start) makes the JPEG/frame
   path read those bytes as a picture and derive garbage pointers, which crash before any return is taken.
   *Fix:* plant the code at a **low fixed address that is never itself a return slot** (`0x02152000`), inside the filler, and
   point the bent slot at it. The decoder still reads filler (zeros) where it expects a frame.

3. **A false positive to beware of.** An early "the CPU reached our code N times" was an artefact: `grep 02151e08` matched the value
   appearing as a *register in the fault handler's dump*, not as an executed PC. Only a trace of the form `] <addr> r2=…` (an actual
   fetch) or a side effect — the marker store, the screen — proves execution. The check script asserts the side effects.

## The code we run

Once control transfers to `0x02152000`, our code (`mkcodelaunch.py`, `payload()`):

- clears `TEE|IEE` in the status/enable register **SPR `0x18`** (this chip's, not the manual's `0x11`; `re/interrupts.md`), masking
  both interrupt vectors so nothing else runs while we spin — the committed build earlier wrote `0x11`, a no-op here, and left them on;
- sets a clean SP (`0x02300000`) and writes `0xdeadbeef` to `0x023a0000` (the marker the check reads);
- fills the compositor's NV21 luma plane at `0x02094a00` (240 × 320) with six 12800-byte grey bands (`0xff,0xd0,0xa0,0x70,0x40,0x18`)
  and the chroma plane at `0x020a7600` with neutral `0x80`;
- programmes the read-out registers — `0xc810=0x013f00ef` (239×319), `0xc828/0xc830` plane bases, `0xc82c/0xc834=0x3c` pitches,
  `0xc818=0x052081` (NV21→RGB565), `0xa854=0x000257ff` byte budget, `0xc800=1` — and fires one composite with `SPR 0xa800 = 2`;
- spins, **feeding the watchdog every pass** (`SPR 0x880c = 0x00050005`, the stock's own reload; `watchdog.c`). A bare spin lets the
  camera's ~7 s watchdog reset even after our code is in control — which is part of why the first camera run rebooted (see below).

`--marker` drops the compositor block (marker + watchdog-fed spin only); `--lamp` replaces it with two calls into the stock GPIO
helpers — `gpio_configure(1,1,0,0)` then `gpio_write(1,1,1)` — to drive PB0 (the lamp) high, `mask=0x01` so only pin 0 is touched,
never the printer pins PB5/PB6 on the same bank.

Result in the model: `0` exceptions, the marker set, and the panel showing the six bands (the screenshot the check validates runs a
gradient `0x18 → 0xff`). The stock firmware draws nothing like it, so the image on screen is proof the code is ours.

## The three constants

These are the emulator's RAM layout; the camera run (below) shows they **transfer unchanged** to the real device:

| Name | Value | Meaning |
|---|---|---|
| `FRAME_BUFFER` / data | `0x02151e00` / `0x02151e08` | first frame buffer; where the chunk data lands |
| `CODE_ADDR` | `0x02152000` | where our code is planted (low; never a return slot) |
| `RETURN_SLOT` | `0x023ffeac` | the word `0x02036500` reads as its return address, 8 below the real slot |

We expected these to move on hardware — the stack especially — and they did not: the same `RETURN_SLOT` and `CODE_ADDR` that
work in `emu` ran our code on the camera (below). The stock firmware is loaded to the same RAM address and the player allocates the
same way, so the layout is identical. The technique (cookie fill to give a valid stack pointer, bend one slot, code at a safe low address)
and the numbers both carry over.

## Triggering on play instead of on page open (`--on-play`)

By default the oversized chunk is **frame 0**, so the overrun fires the instant the Play Back page opens — opening the page reads
frame 0 as its preview. `--on-play` (for a small build or a program alike) instead makes frame 0 a real thumbnail picture and
puts the oversized chunk on a **later frame**, so nothing happens until the clip is actually *played*. The `run_codelaunch_check.sh`
on-play case fires on play with 0 exceptions and the marker set, and stays quiet when the page is only opened.

> **Confirmed on the camera (owner, 2026-12-23).** The `--marker --on-play` build on the card as `MOV00001.AVI`: opening Play Back
> left the menu working (the frame-0 preview is just the filler picture), and **playing the clip froze the device without rebooting** —
> our code running on the play path, exactly as the page-open `--marker` build froze on page open. Then the `--on-play` launch of the
> Rust `demo`: opening Play Back again did nothing, and **playing the clip booted the full demo** (its menu drew, keys worked) — the same
> image-launch as the page-open path, now fired on play. So the deferral works on hardware for both a bare build and a whole image, and
> the deeper play-path return slot `RETURN_SLOT_PLAY = 0x023fff14` transfers unchanged, like the page-open slot before it.

What the deferral costs:

- **Which frame.** Playback is double-buffered: the page preview and even frame indices land in buffer A (`0x02151e00`, the same
  base as frame 0), odd indices in buffer B (`0x021d1e00`). To reuse the whole frame-0 layout (`CODE_ADDR`, the cookie field) the
  oversized chunk must ride an **even** frame ≥ 2; `ON_PLAY_FRAME = 2`. The frames before it must be valid JPEGs so the preview and
  the earlier frame decode cleanly — `mkcodelaunch.py` embeds a small `THUMBNAIL_JPEG` (320×240, "PLAY TO LAUNCH"), used for frame 0
  (the Play Back preview) and the other filler frames.
- **The preview's chunk must start on a 512-byte boundary of the file**, as in the camera's own videos. Elsewhere, the preview is garbled on
  the camera when the gallery holds another item, differently from one time to the next, and a redraw clears it. Found with three valid
  3-frame clips (owner, 2026-12-24): unaligned, garbled; aligned, with the JPEG zero-padded to whole sectors, always clean; the same plus
  JPEG restart markers, always clean. Why is not known, and the emulator shows all three correctly. Shorter Huffman tables were suspected
  first, wrongly: standard ones changed nothing. The oversized chunk keeps the offset within its sector that ran on the camera.
- **A different return slot.** While playing a later frame the stack is at a different depth than at page open, so the word that
  `0x02036500` reads as its return address is **not** `0x023ffeac`. For the committed layout it is `RETURN_SLOT_PLAY = 0x023fff14`, with
  the same 8-byte shift: the real slot is `0x023fff1c` (traced at `0x020366e8`; the neighbours `…f10`/`…f18` each fault).
- **The slot is filler-SIZE-sensitive.** The slot tracks the filler frame **size**, not its content. Measured in emu: swapping the
  thumbnail for a different picture of about the same size (≈2–6 KB) keeps `0x023fff14`, but a big detailed JPEG (90 KB of noise)
  shifted it and broke the landing. So the thumbnail is free to change as long as it stays small; a large one needs the slot
  re-measured. (An earlier varying-size filler experiment put the slot at `0x023fff64`.) A spray of `CODE_ADDR` across the whole
  region is *not* a shortcut: memcpy then takes `CODE_ADDR` as its stack pointer, `0x02036500` reloads r1 from our code's own
  bytes, and its next load faults at `0x020366cc` (tried in `emu` at page open).

Everything else (the cookie fill, `CODE_ADDR`, the stub, the image-launch path) is unchanged; only frame 0 → a later even frame and
`RETURN_SLOT` → `RETURN_SLOT_PLAY` differ. Page-open builds are byte-for-byte what they were.

## On the camera (2026-12-23)

**First run — a reboot.** The owner put the draw build (`mkcodelaunch.py`'s compositor default) on the card as `MOV00001.AVI` and opened Play Back:
the screen froze for 1–2 s (the ~2.7 MiB read) and the camera **rebooted**, no grey bands. The camera recovered. The 1–2 s is too
early for the ~7 s watchdog, so at the time this looked like a crash at the read/redirect.

**Two bugs found by re-reading the code.** (1) The "disable interrupts" step wrote `SR` as SPR `0x11`, the manual's status
register — but on this chip that register is `0x18` (`re/interrupts.md`, measured), so the write was a no-op and interrupts stayed on.
(2) Our code never fed the watchdog; the stock firmware feeds its ~7 s watchdog from its main loop, which our spin replaces, and
no interrupt handler feeds it. So even with our code in control the camera self-resets. (The interrupt *routing* was also measured
here — `0x4804` = 0, every line to vector `0x50` — and the emulator corrected to match; our code still runs in the corrected `emu`, so
the old `0x50`/`0x80` mix-up was never the cause.)

**Second run — our code runs.** A watchdog-safe minimal build (`mkcodelaunch.py --marker`: mask `0x18`, write the marker, feed the
watchdog `0x880c` each pass, spin) on the card as `MOV00001.AVI` **froze the Play Back menu for a minute or two and did not reboot**;
recovery needed the reset button (POWER is polled in software, which our spin with interrupts masked no longer services). Feeding the
watchdog is the *only* change that turns the 1–2 s reboot into an indefinite freeze, and it executes only if our code runs — so this
proves the redirect lands and our code holds the CPU. **Our own code running in RAM on the camera, through a single file on the card,
no flash write and no USB loader.** The three RAM constants transfer unchanged.

**So the first reboot was never a failed redirect.** Our code was already running; the bare draw code simply fell into the
band-draw, and the compositor sequence (the `0xc8xx`/`0xa8xx` reg dance) evidently faults on the real hardware — a reset at ~1–2 s, as
our code reaches the draw, not at ~7 s. The redirect, the cookie fill, the planted code and the constants all transfer; the screen
draw does not. (This also closes the "decode crash" question below: the read-and-redirect path clearly works on hardware, and in
`emu` the redirect fires before any decode — the decoder never runs on our frame.)

**The draw reboot, filmed** (owner, 2026-12-23 evening; the film is not in Git). SHUTTER at 17.32 s, backlight and blue LED out at
20.21 s: **2.9 s from key to reset** (±0.2 s), the menu on screen throughout, no bands. That is a CPU fault, not a hang: the stock
feeds the watchdog with selector 6 (7.31 s) and the fault handler at `0x1c2c` writes selector 5 (1.82 s) then waits for the reset, so
2.9 s ≈ page-open + the ~1 s card read + 1.82 s, where a hang or our code's own final loop would show > 7 s. The film independently
backs the compositor-fault reading above — our code runs, then faults in the band-draw. (It was first logged as "cause undetermined";
the `--marker` run then settled it.)

**Flash verified unchanged.** A read-only dump after the runs (`tools/camdump.py`, two identical passes, kept out of Git) is
byte-for-byte the same day's earlier dump (CRC `9f7ae883`); against `dumps/stock-flash.bin` only the two settings bytes already known
to differ (`0x1f8090`, `0x1f81fc`) do. None of the camera runs — reboot, freeze, lamp, or demo — touched the flash.

**Visible proof — done.** `mkcodelaunch.py --lamp` calls the stock `gpio_configure(1,1,0,0)` then `gpio_write(1,1,1)` to drive PB0, then
spins (watchdog fed). On the camera (owner, 2026-12-23) **the lamp lit and the device stayed frozen, no reboot**. So our code not
only runs but **calls into the stock firmware's own routines and drives a physical peripheral** — our code in control and driving
hardware, avoiding the compositor entirely. The call mechanism (`jabs`/`_call`, return address in r9, no delay slot) works on the
silicon.

**Launching one of our own images — done, flawlessly.** The strongest result, and the one that solves the screen: instead of driving
the LCD from the stub, let the overrun deposit a whole program into RAM and jump to its entry. The file data maps linearly to RAM,
so an image laid out at its own load addresses is placed by the read itself. `mkcodelaunch.py OUT.avi PROGRAM` builds this from any
image via `tools/program_file.py`: zero-fill (cookies in the 2026-12-23 camera build), overlay each image range verbatim (zeroed BSS included), a small stub at
`0x02152000` that jumps to the entry. On the camera (owner, 2026-12-23) a crafted AVI **booted the full Rust `demo`** (`rust-sdk/demo/`)
— its "Rust on the JT5295" menu drew and the keys drove it. Because our images run the real LCD path, there is no compositor to
misfire: **the screen is solved.**

One hardware-specific fix made it work. A bare jump-to-entry rebooted the camera ~1–2 s in: the image's `apx_clock_init` rejects the
*running* stock firmware's timer-control (`SPR 0x9800 = 0x3809`, where a BootROM launch leaves `0x721`) and bails to
`apx_watchdog_reset`. So the stub must normalise the timer first — but `0x9800` is in the 32 kHz domain and silently drops a single
write (first camera attempt, one write: rebooted). The stub now does the SDK's own write-poll-until-readback-`0x721` loop (`clock.c`
`apx_clock_prepare_spi`, up to 768 tries over ~3 s, watchdog fed); with that, the demo launched on the next attempt. Two things that
happened to be fine on this camera but could need the same treatment elsewhere: the PLL pair (`0x8858`/`0x885c`) already matched the
144 MHz profile, and the I-cache lines for the freshly-deposited image are cold. (It all runs in `emu` too — 0 exceptions, the menu
renders — but the emu accepts the timer write instantly, so the retry loop was validated only on the camera.)

The bare compositor band-draw (the `--draw` default) is the one thing that does *not* carry over on its own; a backlight toggle
(`pm[0x54]` bit 6) would be a smaller stub-only visible step, but launching an image of ours is the complete answer.

### Does the read path depend on the JPEG decoder?

No — and the camera run settles it. Traced in the working build (`--pc-trace` on the
parse routines `0x0203c4dc/0x0203d03c/0x0203c9dc`, the reader `0x02063a34`, and our code at `0x02152000`): the parse routines run
**only at boot** (~0.75 s, decoding the flash logo); during Play Back the reader does the 2.8 MiB overflow (`r4=02151e00`,
`r5=002ae200`) at ~5.72 s and control goes **straight to our code at ~5.80 s, with no parse call in between**. The redirect fires
from the raw frame *read*'s corrupted return, before the player ever reaches its decode step — so taking control uses nothing of the
decoder's logic or output.

One caveat keeps the decoder in the picture: **the frame head is still read early** (obstacle 2) — code bytes at the frame start
(`0x02151e08`) crash an early read of the frame before any return is taken, which is why the filler is inert (zeros now, cookies in the camera build) and
the code sits at `0x02152000`. So the method *does* depend on whatever peeks at the frame head tolerating the injected bytes; it is
shaped so it does, and that shaping clearly survives on hardware (our code ran).

Before the camera run it was open whether the real decoder — only *modelled* in `emu` (`core/src/jpeg.rs`) — might crash on the
invalid frame if the redirect misfired. The marker build running on the camera rules that out: the read-and-redirect path works on
the silicon, control reaches our code before any decode, and the decoder never sees our frame.

## Reading the camera's own stack (`--capture`)

`mkcodelaunch.py OUT.avi rust-sdk/camera-app/build/camera.elf --capture` (add `--on-play` for the other trigger) starts the application as before,
but the stub first saves, at `0x023e9000`:

| Offset | What |
|---|---|
| `0x000` | r0 to r31 as they were on arrival; r9 is lost (it held `CODE_ADDR`) and holds `0x023e9000` instead |
| `0x080` | `5354434b`, to tell a real capture from filler |
| `0x100` | the top 512 bytes of RAM, `0x023ffe00..0x023fffff` |

That is below the stack of our programs, where the kernel's loader goes once a program is started from the list. With the application running and the cable plugged in:
`.venv/bin/python tools/apxd.py read 23e9000 300 stack.bin`.

**On play, run on the camera (test V4, 2026-12-24)**, script of commit `ffe5244`, demo build `8d35606eac01d21c`. The demo started and the
debug link worked after a launch from a video. **189 of the 192 words read are the emulator's**, all the return addresses that survive
included. The three others:

| Word | Camera | `emu` |
|---|---|---|
| r28 | `00273b8d` | `00002590` |
| `0x023fff70` | `002ad34c` | `002adf4c` |
| `0x023ffffc`, the last word of RAM | `55555575` | `968f82cb` (`emu` fills RAM with noise) |

What the first two hold was not looked into. In this build (camera and `emu` alike) r1 = `023ffef4`, r2 = 0 (it is loaded from the zero fill),
the first word the copy did not reach is `0x023fff4c`, and the return addresses left above it are `02060280` at `0x023fff6c` and
`020440c4` at `0x023fff7c`.

**On page open, not captured on the camera.** Its one run (the build with the self-addressing fill, 2026-12-24) rebooted the camera after
2 s. Likely cause: the card also held `MOV00002.AVI`. With two clips Play Back opens on the last one, and in `emu` moving from
it to the page-open clip ends in an exception, with either fill; the owner did just that before the reboot. Not confirmed by a run with
the clip alone on the card. Alone, the same clip works in `emu`. The on-play clip works in `emu` with one clip or two, and ran on the camera with `MOV00002.AVI` present.

## Relation to the audit

This is the "what it could be used for" paragraph of `video-parser.md` carried one step further: there, finding 1 reached the stack
and loaded SP from the file (`r1 = 41414141`) but *no return address was controlled and no code was run*; here a return address is
controlled and code runs. It is now shown end to end that a card-resident program **runs** on the stock firmware with no flash write
and no USB loader: the marker build held the CPU, the lamp build drove hardware, and a full image of ours — the Rust `demo` — **booted
with a working screen and keys**, all on the camera (above). The "useful and visible on the device" goal is met.
