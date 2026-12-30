# Clock gates, the card, JPEG and sound: how it was measured

What was found is in the [hardware reference](../docs/hardware/README.md); this is how. All on one
camera, by short assembler programs loaded into the RAM over USB behind the start-up of the
reference's examples, with the CPU at 144 MHz. Each left its results in the RAM and went back to the
BootROM's loader, which read them.

| Question | How | Result |
|---|---|---|
| Does SPR `0x4000` stop the CPU? | Timer 0 due after 50 ms, its interrupt on; one bit written; timer 0 read eight `l.nop` later. All 32 bits | 0 ticks gone and no interrupt served, for each; the register reads 0. That the interrupt would have come was not checked by itself |
| Do the vectors move? | Timer 1 at 1000 a second for 20 ms; one handler reached through on-chip `0x50`, another through `0x02002050`, the base in `CPU_VBASE` | 20 interrupts by the second, none by the first |
| Is a gate a clock gate? | Timer 1 counting, its bit set, 10 ms, cleared | the count stood at 5626 and went on from there; period and count written meanwhile were lost |
| Which gate is whose? | Each of the 64 bits in turn. For one register of each peripheral: `0x40` written; the bit set; `0x80` written; the bit cleared; read | the register still held `0x40` for the peripherals of the table, each with one bit only |
| The UART, copies, the free-running counter | with each bit set, a byte sent and 4096 bytes copied by channel 0, looked at after 36,000 cycles | bit 19: the byte not sent. Bits 4 and 8: the copy not done. The counter never stopped |
| What are bits 0, 1, 2, 5? | the scan stopped at each. Then: set and cleared by code in on-chip RAM that touches nothing else for 1000 turns | 0 and 1: never came back. 2 and 5: came back, and the PSRAM read as before |
| The factory words after the ROM's lock | the ROM's own steps again | three times 0; `FACT_CON` reads `0x308` before and after |
| Bit 1 of `SD_CON` | the first transfer after the set-up with the bit still set, a reading; in another run a writing of random words to a free sector, read back | both ended with bit 15 at once, the same data |
| The card's speed | one command 25, then one command 18, over 4.2 MB at 24 MHz and 10.5 MB at 48; one card of 31.5 GB | the table of `soc/sd.md`; no error bit |
| What does the JPEG decoder take? | files made by Pillow, quality 90, of a chequered picture; the result compared with Pillow's own decoding | 4:2:0 and 4:2:2, up to 4080 wide: 2 levels off on average. The others: 35 to 116 |
| How large does it encode? | 320 x 240 enlarged; the file opened on the computer, reduced again and compared | right to 4000 x 3008; from 4096 the size modulo 4096 |
| Sound both ways, the codec's registers | the microphone recording 6 s while tones of 1 kHz, 200 ms each, played; one register changed for one tone, a tone as set up between any two | 1 kHz in the recording: 8793 to 8989 for all of them, 50 in silence, 4215 at half the level |

Traps met: a word in the RAM is low byte first; the counter `FRC_CNT` does not take a write while it
runs, so take differences; the first tones are quieter, so a change must be compared with a tone as
set up beside it, not with the first one.
