# cputests: how the CPU behaves and how fast it is

A RAM image that waits for work. `run.py`, on the computer, assembles short pieces of code, writes them into free RAM over the debug link, and reads the results
back. Nobody needs to press anything, and a new question needs no new image. **Run on the camera on 2026-12-23: [RESULTS.md](RESULTS.md).**

| Set | Tests | What |
|---|---|---|
| `speed` | C1 | cycles per instruction: arithmetic, multiply, divide, loads and stores, jumps, calls, special registers |
| | C2 | main RAM and on-chip RAM: read, write, copy |
| | C3 | caches: size, line, number of ways, cost of a miss, what a store to a line that is not cached does |
| | C4 | C2 again while a frame goes to the screen. Not covered: the camera sensor's transfers |
| `values` | C5 | multiply, divide, shifts, carry in odd cases, division by zero, unaligned loads and stores. Only instructions the stock firmware uses |
| `faults` | C7 | system call, trap, reserved opcode, load from nowhere, unaligned jump, with our own handlers on the vectors |
| `optional` | C6 | instructions the stock firmware never uses: `l.ff1`, `l.cmov`, `l.ror`, `l.ext*`, `l.mac`, `l.lwa`, ... |

    PATH=$PWD/../../.venv/bin:$PATH make
    ../../.venv/bin/python check_writes.py            registers written, in the emulator
    ../../.venv/bin/python run.py speed --emulator    any set without a camera
    ../../.venv/bin/python ../../tools/ramlaunch.py build/CPUTESTS.APX     (card unmounted, broker running)
    ../../.venv/bin/python run.py --single speed      then values, optional, faults; relaunch after a stop

`faults` and `optional` may stop the camera. They go one job at a time, each named before it is sent, and the script stops at the first that does not come back.
The SDK's notes say that system calls, traps and unknown opcodes never reach a handler. But the loader leaves the CPU on the BootROM's vectors (SPR `0x18` bit 14
clear, `re/interrupts.md`), which may be the reason; here the bit is set while such a job runs.

How it measures: timer 3 at the CPU's clock, before and after; the least of 5 runs, after one that fills the caches. Cycles per instruction come from the difference
between a loop run 300 and 100 times, less the same for an empty loop. In the emulator this gives back exactly the figures the emulator is built with. Those say
nothing about the chip.

## Safety

RAM only; no flash, card, sensor or printer driver is in the image. Stops if the head supply PB6 reads high, else drives PA9 (strobe) low first. Interrupts stay
masked. `check_writes.py` checks the register writes of all four sets. POWER held 3 s turns the screen off; the camera goes off when it is let go.
