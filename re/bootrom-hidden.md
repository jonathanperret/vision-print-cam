# The hidden first KiB of the BootROM

The BootROM holds about 26 KiB at `0x100000` (the last code and data are at `0x1069xx`). Its first KiB, `0x100000..0x1003ff`, reads as zeros: by loads with the cache on or off, through the ROM's
own read helper (`0x102620`, so code running in the ROM reads zeros too), and the chip's copy channels cannot read the ROM at all
(`rust-sdk/romread`, 2026-12-24). `dumps/bootrom.bin` therefore has zeros there. The readable part calls into it
(`l.jal 0x100174`, `0x100198`, `0x1001c4`; the reset stub at `0x104864` goes to `0x100300`), so it holds code.

On 2026-12-25 we worked out what that code does without reading it, on the second camera (chip `5e4015`), from RAM only.
The result is [bootrom-hidden/listing.txt](bootrom-hidden/listing.txt): what each of the 256 words does is worked out
(among them the zero words). Three only change nothing, so which instruction they are is not known; nor is what `0x10006c` is for ("Still open", below). It is a reconstruction of what each word does, not a dump.

## Method

The hidden code executes normally; only reading it is blocked. `rust-sdk/romprobe` runs on the camera and takes requests over the debug link
(`tools/romprobe.py`): an address, a value for each register, a timer period. For each request it

1. puts its own three-word stubs on the interrupt vectors (`0x20..0xe0`, vector base SPR `0x50` = 0, SPR `0x18` bit 14),
2. sets r1..r31 to the requested values and the flag as asked, starts timer 3 (`0x9830 = 0x1809`, period in `0x9838`, line 3 on vector `0x50`),
   and jumps to the address,
3. in the interrupt: saves where the code was stopped (SPR `0x40`), the registers and SPR `0x18`, stops the timer and returns to its own code,
4. compares a 2 MiB area of RAM (`0x02100000..0x02300000`) with a pattern and reports the words that changed.

What makes the answers readable:

- every register starts with its own value, pointing into that area (`r[n] = 0x02100000 + n * 0x10100`, or the same with `32 - n`),
  so "r4 came back as r7's value plus 12" names the instruction;
- every word of the area holds a value made from its own address (and is an `l.adrp`, the one instruction this chip refuses: a jump into
  the area is caught on vector `0x70`), so a load says where it read and a store shows as a changed word;
- each address is entered with two sets of register values and with the flag clear and set, which separates constants from register
  contents and shows which way a conditional branch goes;
- the effect of one instruction is the difference between the results of two neighbouring entry addresses.

Seen on the camera:

- With period 1 the interrupt is pending when the jump is made. In our own RAM code it is then taken before the first instruction, or
  after one with a longer period (the self-test: period 9 to 13 stops after exactly one instruction, the first fetch being a cache miss).
  **In the ROM it is taken a few instructions later** (two to eight), and a taken jump is always executed first. The stop point is
  repeatable for a given entry address and register values.
- Running the timer longer walks further: periods 1 to about 12 give successive stop points, which traces a path
  (`bootrom-hidden/trace.py`).
- A probe that returns to the probe program (through r9) is reported as vector 0 with a stale stop address `0x100010`.
- After one probe (`0x10006c`, a call to `0x13ee58`) every later probe was stopped in our own code before the jump: some interrupt stays
  pending. The sweep therefore runs the self-test after every probe and restarts the program when it fails.
- **One instruction at a time** (found late, 2026-12-25 afternoon): with the timer's period and the delay before the jump (`sled`, one cycle
  each, eight to a period, kept to 7 or less) stepped together, each run stops exactly one instruction after the one before, from the first
  instruction on (`hand.py` `steps`). The registers at each stop then name every instruction, branches included; this settled the loop at
  `0x100388..0x1003fc`. The memory scan after a run must be left out when the code under test moves the stack (`0x100380`): with it the
  program went down.
- **The chip's registers can be read and written from the computer**: two routines of two instructions written to RAM (`l.mfspr r3,r4,0`,
  `l.mtspr r4,r3,0`, each with `l.jr r9`) and run like any target (`hand.py` `spr`, `spr_write`). A register read before and after one step
  shows a write that changes no CPU register: `0x9268` and `0x9264` took the values given (`0x1001c8`, `0x1001dc`), `0x8850` too (`0x10033c`).
  Read on this camera, running our probe: `0x8848` = `0x01000003`, `0x8850` = `0x13000001`, `0x9000` = `0x01115084`, `0x880c` = `0x1d`
  (whatever is written), `0x8878` = `0x7fff`, `0x8808` = 0. Reading a register that does not exist gives `0x65803200` and vector `0x20`
  at the next instruction; writing one does nothing.
- **A write made harmless shows its instruction**: entered with r3 holding what the register already holds and r4 = -1, the stretch
  `0x10032c..0x100354` runs through. With the ROM's own r4 = -4 it clears bits 0 and 1 of `0x8850` and `0x8848`, the clock selection our
  programs run on, and the camera freezes for good (no watchdog restart: off and on, or the reset button).
- **`0x100054` and `0x100074` are `l.rfe`** (`bootrom-hidden/rfe.py`, camera, 2026-12-25). Runs entered there did not come back, whatever the
  registers held (tried at `0x54`), because what `l.rfe` takes is not in them: with SPR `0x40` pointed at a routine of ours in RAM each goes there,
  for three addresses, like an `l.rfe` of ours in RAM; a run without `l.rfe` does not. After an `l.rfe` SPR `0x40` reads `0x100010`, the entry of
  the start-up, so the earlier runs were sent there (inferred). Why the watchdog brought the camera back from `0x54` and not from `0x74` is not known.
- **Exact words, where the effect does not give every bit.** "Sure" in the listing is about the effect. A jump uses all its bits, so the zero words and
  `0x10006c` (`0x0400fb7b`) are known exactly. `l.rfe` and `l.nop` have bits that change nothing, so these are guesses. In the readable ROM the one
  `l.rfe` in code (`0x104944`) is `0x24000000`, the word after it is `0x15000000`, and all six `l.nop` are `0x15000000`. Hence:
  `0x100054` and `0x100074`: `0x24000000`, very likely; `0x100058` and `0x100078`, each just after an `l.rfe`: `0x15000000`, very likely;
  `0x100070`, before one: `0x15000000`, plausible only. Running them cannot confirm it.
- A zero word is `l.j` to itself: a run entered there stays there however long the timer. The words listed as zero were each seen to do so;
  `0x100058`, `0x100070` and `0x100078` move on to the next word and change nothing: no register, flag or memory, and none of 184 of the chip's
  special registers (`bootrom-hidden/regcmp.py`, camera, 2026-12-25; the same comparison sees the write of `0x1001c8`). Nor SPR `0x40`: a run
  through `0x100070` into the `l.rfe` arrives where it points.

## What it holds

| Range | What |
|---|---|
| `0x100000..0x100053` | Entry table: `l.j` every 8 bytes, each followed by a word that does nothing. Targets `0x1025e4`, `0x102620` (the read helper), `0x104864` (reset), `0x1020f8`, `0x101f44`, `0x10200c`, `0x10220c`, `0x102254`, `0x100c44`, `0x103d94`, `0x104878` (interrupt entry, vector `0x50`) |
| `0x100054..0x10007f` | `0x60`: `l.j 0x100174`; `0x68`: `l.j 0x100198`; zero words at `0x5c`, `0x64`, `0x7c`; `0x58` and `0x78` change nothing and move on. `0x6c` executes as `l.jal 0x13ee58` (one step lands there), past the end of the ROM, which makes no sense as code (the word is `0x0400fb7b`); `0x54` and `0x74`: `l.rfe`; `0x70` changes nothing either |
| `0x100080..0x1000a3` | Routine: `0x1001c4(word at 4(r3))` |
| `0x1000a4..0x1000eb` | Routine: compares the words at 4(r3) and 8(r3); calls `0x1001c4` with the word at 8(r3), XORed with `0x5e0651f1` only when the two are equal |
| `0x1000ec..0x100173` | Dispatcher on the number in r4: 0 and 4 return; 1 `0x100bdc`; 2 `0x100c00`; 3 `0x1000a4`; 5 `0x103b08` (reads register `0x9268`); 6 `0x103ad8` (clears bit 5 of `0x9000`); 7 `0x100080` |
| `0x100174..0x100197` | Calls the dispatcher with number 0: does nothing. The readable ROM calls it from `0x1012e4`, `0x10138c`, `0x1019f0` |
| `0x100198..0x1001c3` | Calls the dispatcher with number `((r4 >> 2) & 3) + 4` |
| `0x1001c4..0x1001f7` | Takes a key in r3: writes it to register `0x9268`, writes `0xeff43caf` to `0x9264`, then sets bit 5 of `0x9000` (the flash's SPI control). All three seen in the registers |
| `0x1001f8..0x1002ff` | 66 zero words |
| `0x100300..0x1003ff` | Start-up, where the reset stub goes. Saves r14..r26; clears bits 0 and 1 of `0x8850` then of `0x8848`; r22 = `0x4f74` (the ROM's variables); calls `0x103c74`, `0x1039d0`, `0x100b84`; passes the key at 48(r22) to `0x100bbc`; then the loop over the table of sources, which goes on in the readable part at `0x100400` |

Numbers 1, 2 and 3 of the dispatcher are not reached through `0x100174` or `0x100198`.

## The order of start-up sources

Seen one instruction at a time on the camera, and read in the readable part (`0x100400..0x100477`, the table at `0x106234`).

The table has nine entries of 16 bytes: routine, mask, wanted value (16 bits), code when the mask does not match, number of tries, code when
they are used up. The word before it (`0x106230`) is their number, 9. r2 is the current entry, r24 the count of tries, r26 the pins sampled
by `0x103c9c` (0 unless `0x8878` bit 15 and `0x8808` bit 0 are set: then PE10 as bit 2, PA3 as bit 3, and bit 1, so 2, 6, 10 or 14).

Each turn of the loop (`0x10037c`) feeds the watchdog (`0x880c` = r18 = `0x5001d`), resets the stack to `0x4f6c` and reads the code in r14:

- bit 0: sample the pins first;
- bits 1 and 2: 0 stay on the entry, 1 go to the first entry, 2 go to the last entry (and clear the count of tries), 3 go to the entry before,
  unless already on the first;
- bits 3 and 4: 1 clears the count of tries, 2 adds one to it.

Then (`0x100420`): tries used up, the entry's last code is taken; mask and pins not matching, its other code; else its routine is called and
what it returns is the next code. The first code is 5 (sample, last entry). The entries all give code 6 (the entry before) when their mask
does not match, and the card routine returns 6 without a card.

| # | Routine | Mask, wanted | What |
|---|---|---|---|
| 9 | `0x103364` | `0xe`, 2 | Loader on a clocked port (register `0x8804`): 16-bit words to on-chip RAM from 0 until PA3 is high, then jumps to `0x10` |
| 8, 7 | `0x103484`, `0x1035e4` | `0xe`, 6 and 10 | Loaders on the second SPI port (`0x9010..0x9020`, as we read them): a length of two bytes, the data to on-chip RAM, jump to `0x10` |
| 6 | `0x103730` | `0xe`, 14 | Serial port loader: sends `S`, waits for `:` |
| 5, 4 | `0x1037bc` | none | The flash on this camera's pins (`0x8344` bit 20, PA8, 10, 11), twice |
| 3 | `0x1037f8` | none | The flash on other pins (`0x8344` bit 21, chip select PA9) |
| 2 | `0x103834` | none | The SD card (bank A 0, 1, 3), then the same header routine `0x100478` |
| 1 | `0x10385c` | none | The USB loader |

The walk goes from 9 down to 1: on the camera, with r26 = 0, entries 9, 8 and 7 were each left with code 6. So in normal use: the flash
twice, the flash on the other pins, the card, the USB loader, where it stays (the first entry has no entry before). This agrees with what
cameras did: no start from the card while the flash is valid, and the loader when the flash cannot be read. **Not tried on a camera: a start from the
card with an invalid flash.** Read in the ROM: the header routine `0x100478`, which the flash and the card share, returns 6 (the entry before) when it
finds no header (`0x1006d4`).

**In the emulator** (2026-12-25) this code runs from the reset on: with an invalid flash it goes 5, 4, 3, 2 and starts a card that holds the header, and
without one it ends in the USB loader ([emu/README.md](../emu/README.md), "Power-on"). That is what the code does with the emulator's flash and card,
not something seen on a camera.

## Checked again in the emulator

`emu/core/src/hidden.rs` holds the listing as instructions, made by `emu/tools/hidden_rom.py` (run it after a change of the listing). A test repeats there the 1,031 runs of `sweep.py`
in `history.jsonl` that were not stopped before the jump, with the same registers: each comes by the place where the camera's was stopped, with the same registers, flag and memory.
This found two words listed the wrong way round, `0x1000a8` and `0x1000ac` (the two loads of the routine `0x1000a4`; the routine does the same either way), now
corrected.

## What the flash key does

Tried on the camera (2026-12-25, `bootrom-hidden/keytest.py`, reads only): with bit 5 of `0x9000` set, what comes in from the flash is XORed with a
sequence made by a 32-bit shift register. `0x9268` is its state, not a fixed key, and `0x9264` is its feedback:

    step(k) = k & 1 ? ((k ^ feedback) >> 1) | 0x80000000 : k >> 1

- By DMA: each 32-bit word (little endian) is XORed with the state, then one step.
- Byte by byte: one step, then the byte is XORed with the low 8 bits of the state. So the two ways give different data.
- The flash address plays no part. A state of 0 changes nothing. Bit 0 of the feedback does not count.
- This gives all 4,352 bytes of 16 readings exactly, and `0x9268` after each: two flash addresses, four keys, four feedbacks.

It explains the ROM: `0x103b08` keeps `0x9268` after a read and `0x100bdc` puts it back before the next, so the sequence goes on from one read to
the next. The first word read by DMA is XORed with the key itself, so this hides little. The stock flash does not use it.

## Still open

- The three words, factory settings by their use, that the start-up reads from the port `0x9940..0x9948` (`0x1039d0`), of which the first, XORed with `0x5e0651f1`, is the key passed to `0x100bbc`: not read on the camera.
- What `0x10006c` is for. "Data" is doubtful: no program can read them as such. The KiB's own load at
  `0x100088`, entered with r3 = the address less 4, gives the true words of the readable ROM and zeros for eight words of the KiB, these two
  among them (`bootrom-hidden/inside.py`, camera, 2026-12-25). Nothing in the readable ROM jumps to them, holds their address or builds it, and nor
  does the known code of the KiB. Left: words that nothing uses, words that something else than the CPU reads (a check of the ROM at the factory),
  or a KiB that is hidden only once the ROM has started. For the last, no lock was found: on the way to a normal start the ROM writes the clocks
  (`0x8850`, `0x8848`), pins, the port of the factory words (`0x9940..9948`), the watchdog and `0x8878`, whose bit 15 it clears once. That bit can be set
  again and stays set, and the KiB still reads as zeros (`bootrom-hidden/latch.py`, camera, 2026-12-25). The flash bootstrap's writes (clocks, pins, RAM
  chip, power chip) were listed too, and none looks like one; they were not tried. So most likely the KiB can be fetched and never read, by
  design (inferred): it holds the code that makes the flash key (`0x100080..0x1000e8`, `0x1001c4`).
- What reads `0x9264` other than this, and whether data sent to the flash is changed too (not tried: a changed command could be an erase).

## Files

- `rust-sdk/romprobe/`: the program on the camera. `build/romprobe.elf` is the build that was used (`385cb75c8b13fb09`).
- `tools/romprobe.py`: the computer's side of one probe.
- `bootrom-hidden/`: `sweep.py` (a pass over a range, with the self-test, the restarts and the request to the owner when the camera is
  frozen), `relaunch.sh` (starts `APPS/00probe.elf` from the application's list by keys over USB, because the hand-over to the USB loader
  fails from an application started from the flash: `re/cold-start.md`), `trace.py`, `p.py` (the addresses of that build), `hand.py` (probes by hand: restarts the probe by itself, asks the owner when the camera is frozen, one instruction at a time, the chip's registers), `pair.py` (one register changed at a time),
  `cand.py` (the instructions, by hand, with how sure) and `detail.py` (the map on the owner's page, `run/camera-detail.html`),
  `listing.txt` (made from `cand.py`), `history.jsonl` (every probe: 1,387 up to the first pass, with approximate times before 12:41, then
  one line per probe).
