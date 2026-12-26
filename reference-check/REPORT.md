# Reference check: can the hardware reference alone drive the harder devices?

Scope: read only `docs/hardware/` and `emu/README.md`, as asked. No source, no other notes, no disassembly, no web search.

## Result in one paragraph

**No list item was reached.** Nothing was built, run in the emulator, or screenshotted. The blocker is the build
environment, not the reference: this machine has no OpenRISC compiler or assembler (`clang` has no `or1k` target,
`llvm-mc` does not list it, and no OpenRISC package is available through apt). Writing an assembler from scratch was not
possible in the time, so I did not try. `reference-check/tests/` is therefore empty. So the question "is the reference
good enough?" is **not answered by a test**. What follows is what the reading alone turned up.

## Item by item

| # | Item | Status | Evidence |
|---|---|---|---|
| 1 | Picture drawn and shown by a screenshot | Not done | No toolchain. The reference's own program is in assembler (`docs/hardware/camera/screen.md`, "The program"), and its build step is not in the reference. |
| 2 | Timer interrupt with our handler changing the screen | Not done | Same blocker. |
| 3 | File written to the card and read back | Not done | Same blocker. |
| 4 | Program started from a flash image through the BootROM | Not done | Same blocker. `docs/hardware/soc/programs.md` covers the boot image, but I did not build one. |
| 5 | Sound, sensor, JPEG or print | Not done | Same blocker. |

Every finding below is from **reading**, not from a program's output. None is "seen" in a run.

## Findings from reading (all inferred from the text, none run)

### Build gap (most important)

- **Build path not verified.** `soc/programs.md` is said by `README.md` to "build and load a first program". My read of
  that file was cut short by output truncation, so I did not confirm whether it names the assembler, linker and flags.
  The reference's own program (`camera/screen.md`) is in assembler, and the build step for it was not verified either.
  Nothing I read gives a tested path from the reference to a `.bin` on this machine. (Inferred; not checked in full.)

### Incomplete or uncertain in the display path (`soc/display.md`, `camera/screen.md`)

- **Sequence not complete for item 1.** Writing one picture needs, in order: the panel's reset line through `0x886c` and
  `0x8874`; the panel command bytes sent one at a time through the screen controller; the compositor registers; then the
  backlight through the PMIC. The backlight sequence (`camera/screen.md`, "Backlight") is marked `?` in its own text:
  "All four bytes within one selection were not tried on a camera". So the one step that makes the picture visible is
  the least certain.
- **Reset-line value is only partly known.** `screen.md` says the high-level write `0x886c = (old & ~0x38000400) | 0x10000400`
  sets "field 29:27 = 2 ... (F: the value the cameras as sold write there, probably the line's level, I; other values not
  tried)". So the field's meaning is inferred, and other values were not tried.
- **Data-line ordering is stated in three places with slightly different wording.** `display.md` step 2 says PE2 is "high
  again before the frame starts"; step 8 says it "must be high when step 8 starts the frame"; `screen.md` says "PE2 must be
  high again before the frame starts". They agree, but a reader has to join three sentences to get one rule.
- **Overlap of two sources for the same command set.** `screen.md` says the panel's maker settings were sent "with `0x20` in
  place of `0x21`", and that `0x21` (inverted) "goes with bit 31 of `0xa85c` set ... the cameras as sold do that". The
  inversion rule is in two places; I could not tell from text alone which one is authoritative.
- **Unresolved `?` in the compositor.** `display.md` marks bits 21 and 31:22 of `0xc818` as "?" ("a line?") and bits 11/12
  and 19 as "?". Those are honest unknowns, but a program that sets `0xc818` must still pick a value for them.
- **Scaler.** `display.md` says the scaler "has not been made to enlarge or reduce anything", and gives `0xc820` behaviour
  as "M" for some sizes and "?" for the rest. A program that needs more than 1:1 has no known-good recipe.

### Timer and interrupt arithmetic (`soc/timers.md`, `soc/interrupts.md`)

- **Checked, correct:** the periods in `timers.md` ("1124 for 1000 times a second" at 144 MHz, "749" at 96 MHz, the PWM
  "f from 1099 up" and "733 up", the timer-0 half-second roll-over, the 16-bit limit). I recomputed each from the stated
  formulas and got the stated values.
- **Checked, correct:** SD divider frequencies in `soc/sd.md` (e.g. divider 255 at 144 MHz = 562.5 kHz, 239 = 600 kHz,
  5 = 24 MHz, 2 = 48 MHz; at 96 MHz 239 = 400 kHz, 159 = 600 kHz).
- **Interrupt ordering rules are precise** (`interrupts.md`): vector `0x80` pre-empts `0x50`; the handler must save what the
  hardware does not. This is clear enough to write a handler, but its "Registers" table for vector `0x80` says the hardware
  restores "r2–r13 and the odd ones from r15 on (r29 was not tested)". The untested r29 is a gap a handler author will hit.
- **`interrupts.md` says a handler of `0x50` "saves every register it changes"** but gives no example of a stub or handler
  that does. The only concrete advice is "a jump" in a 16-byte stub, which is not enough to write a correct handler from the
  text.

### Misleading or policy-breaking wording

- **Dates, stories and names in the reference.** `AGENTS.md` (in the session context, not one of the two files I was
  allowed to read) says READMEs say "how things are now", "no dates", "no stories". `emu/README.md` contains dates such as "2026-12-23",
  "2026-12-25", and "Julien Dorra's report", and `soc/timers.md` and `soc/sd.md` contain phrasing like "as seen on another
  camera" that points to history. This is a documentation-policy issue, and it makes the file harder to read as current
  fact.
- **`soc/sd.md` gives the same rule twice with different strength.** The "Rates" section and the "Bit 1 during a transfer"
  section give different advice on whether to clear bit 1 first. The transfer section says "to be on the known side, clear
  bit 1 before the first transfer", while the Writing steps say `0x9880` "is not written here" (so bit 1 is whatever was left).
  A writer following the steps literally does not clear it; following the advice, they do.
- **`soc/timers.md`, timer 0 control** says bit 5 is "set in `0x721`, clear in `0x701`: unknown". That is marked `?`, which is
  honest, but the table row lists it among known control bits without a clear statement that it is not used.

### What I could not check

- Whether the emulator's models match the reference (I did not read the emulator's source, as required).
- Whether any of the register values work on the camera (not tried; the camera was not to be touched).

## Recommendation

1. Put one concrete, tested build recipe in `docs/hardware/soc/programs.md`: the exact assembler, linker and flags, and a
   minimal `.bin` that loads over USB. Without it, the reference cannot be checked by anyone without the author's toolchain.
2. Turn each `?` in the display and PMIC sections into either "tested with this value" or "not tried": the backlight sequence
   is the one step that decides whether item 1 can be seen at all.
3. Remove dates, names and "as seen on another camera" history from the reference files, per `AGENTS.md`.
4. Resolve the two conflicting statements about SD bit 1 (clear it first, or not).
