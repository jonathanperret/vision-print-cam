# The hidden first KiB of the BootROM

The BootROM is 18 KiB at `0x100000`. Its first KiB, `0x100000..0x1003ff`, reads as zeros: by loads with the cache on or off, through the ROM's
own read helper (`0x102620`, so code running in the ROM reads zeros too), and the chip's copy channels cannot read the ROM at all
(`rust-sdk/romread`, 2026-12-24; in Git up to `bbe8404`). `dumps/bootrom.bin` therefore has zeros there. The readable part calls into it
(`l.jal 0x100174`, `0x100198`, `0x1001c4`; the reset stub at `0x104864` goes to `0x100300`), so it holds code.

On 2026-12-25 we worked out what that code does without reading it, on the second camera (chip `5e4015`), from RAM only.
The result is [bootrom-hidden/listing.txt](bootrom-hidden/listing.txt): of 256 words, 210 instructions worked out, 23 likely, and 23 open
(11 of which freeze the camera when entered with made-up register values). It is a reconstruction of what each word does, not a dump:
a word that is data cannot be recovered this way.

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
- **Some entries freeze the camera for good** (the debug link stays listed and answers nothing; no watchdog restart; power off and on, or the
  reset button, brings it back): `0x100054`, `0x100074`, `0x10033c..0x100354`, `0x10037c`. Others only stop the program and the watchdog
  restarts the camera (`0x100070` once). The stretch `0x10033c..0x100354` writes hardware registers whose numbers it has just loaded
  (`0x8848`, a clock select, and `0x8850`); with made-up values that most likely stops the clock the watchdog counts on (inferred).

## What it holds

| Range | What |
|---|---|
| `0x100000..0x100053` | Entry table: `l.j` every 8 bytes, each followed by a word that does nothing. Targets `0x1025e4`, `0x102620` (the read helper), `0x104864` (reset), `0x1020f8`, `0x101f44`, `0x10200c`, `0x10220c`, `0x102254`, `0x100c44`, `0x103d94`, `0x104878` (interrupt entry, vector `0x50`) |
| `0x100054..0x10007f` | `0x60`: `l.j 0x100174`; `0x68`: `l.j 0x100198`; `0x6c`: `l.jal 0x13ee58`, past the end of the 18 KiB we dumped (more ROM there, or data); `0x54`, `0x70`, `0x74` not understood (they freeze or stop the camera) |
| `0x100080..0x1000a3` | Routine: `0x1001c4(word at 4(r3))` |
| `0x1000a4..0x1000eb` | Routine: compares the words at 4(r3) and 8(r3); calls `0x1001c4` with the word at 8(r3), XORed with `0x5e0651f1` unless the compare skips it |
| `0x1000ec..0x100173` | Dispatcher on the number in r4: 0 and 4 return; 1 `0x100bdc`; 2 `0x100c00`; 3 `0x1000a4`; 5 `0x103b08` (reads register `0x9268`); 6 `0x103ad8` (clears bit 5 of `0x9000`); 7 `0x100080` |
| `0x100174..0x100197` | Calls the dispatcher with number 0: does nothing. The readable ROM calls it from `0x1012e4`, `0x10138c`, `0x1019f0` |
| `0x100198..0x1001c3` | Calls the dispatcher with number `((r4 >> 2) & 3) + 4` |
| `0x1001c4..0x1001f7` | Takes a key in r3; reads register `0x9000` (the flash's SPI control; `0x01115084` when probed), sets bit 5, very likely writes it back. Four of its words show no effect: probably register writes with the key |
| `0x1001f8..0x1002ff` | 66 words that do nothing |
| `0x100300..0x1003ff` | Start-up, where the reset stub goes: saves r14..r26, writes hardware registers (the stretch that freezes), calls `0x103c74`, `0x1039d0`, `0x100b84`, `0x100bbc`, then walks the table of start-up steps at `0x106234` (entry number to address: shift by 4, add the base, minus 16). The loop continues in the readable part at `0x100400` |

Numbers 1, 2 and 3 of the dispatcher are not reached through `0x100174` or `0x100198`.

## Still open

- `0x10033c..0x100354`: probe again with r3 and r4 holding what the real start-up would have (`0x8848`, `-4`), so that the write is harmless.
- `0x100054`, `0x100070`, `0x100074`.
- `0x1001c8`, `0x1001d4`, `0x1001dc` and which register the key goes to.
- Branch targets in `0x100388..0x1003f4`: traces with longer periods.
- What is at `0x13ee58`.

## Files

- `rust-sdk/romprobe/`: the program on the camera. `build/romprobe.elf` is the build that was used (`385cb75c8b13fb09`).
- `tools/romprobe.py`: the computer's side of one probe.
- `bootrom-hidden/`: `sweep.py` (a pass over a range, with the self-test, the restarts and the request to the owner when the camera is
  frozen), `relaunch.sh` (starts `APPS/00probe.elf` from the application's list by keys over USB, because the hand-over to the USB loader
  fails from an application started from the flash: `re/cold-start.md`), `trace.py`, `p.py` (the addresses of that build),
  `cand.py` (the instructions, by hand, with how sure) and `detail.py` (the map on the owner's page, `run/camera-detail.html`),
  `listing.txt` (made from `cand.py`), `history.jsonl` (every probe: 1,387 up to the first pass, with approximate times before 12:41, then
  one line per probe).
