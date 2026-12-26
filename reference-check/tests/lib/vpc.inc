# Helpers shared by the tests of reference-check/. Every register number and
# bit used here is taken from docs/hardware/ (the page is named where it matters).
#
#   .include "vpc.inc" at the top of a test (build.sh puts this folder on the path)
#
# Macros use r3 and r4 (and r5/r6 where stated). Routines: arguments in r3/r7,
# return with l.jr r9 (call them with l.jal).
#
# NOTE: l.ori and l.andi take 16-bit immediates, and GNU as 2.42 truncates a
# larger one silently (l.ori r3,r3,0x01000000 becomes l.ori r3,r3,0). So the
# macros below build full 32-bit values in r4 with movhi/ori.

.macro SETSPR spr, val                 # write a 32-bit constant to a special register
    l.movhi r3, hi(\val)
    l.ori   r3, r3, lo(\val)
    l.mtspr r0, r3, \spr
.endm

.macro SETBITS spr, bits               # read, or in these 32-bit bits, write back
    l.mfspr r3, r0, \spr
    l.movhi r4, hi(\bits)
    l.ori   r4, r4, lo(\bits)
    l.or    r3, r3, r4
    l.mtspr r0, r3, \spr
.endm

.macro CLRBITS spr, bits               # read, clear these 32-bit bits, write back
    l.mfspr r3, r0, \spr
    l.movhi r4, hi(~(\bits))
    l.ori   r4, r4, lo(~(\bits))
    l.and   r3, r3, r4
    l.mtspr r0, r3, \spr
.endm

.macro WAIT_TURNS n                    # a loop of about 8 cycles per turn (ram.md)
    l.movhi r4, hi(\n)
    l.ori   r4, r4, lo(\n)
1:  l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    1b
    l.nop
.endm

# Stack, interrupts off, the watchdog stopped, USB detached, timer 0 running.
# The clock is left as it is. Uses r1, r3, r4.
.macro BASE_SETUP
    l.movhi r1, 0
    l.ori   r1, r1, 0x4e00            # stack, on-chip RAM
    CLRBITS 0x0018, 0x6               # interrupts off (bits 1, 2)
    SETSPR  0x880c, 0x5500            # watchdog stopped (clocks-power.md)
    CLRBITS 0xa004, 0x40              # USB detached (bit 6, boot.md)
.endm

# Clock to 144 MHz as clocks-power.md gives it. Uses r3..r6. Timer 0 first.
.macro CLOCK_144
    SETSPR  0x9800, 0x721             # timer 0: the 32768 Hz oscillator
    SETSPR  0x9808, 0x3fff
    l.movhi r5, 0x112a
    l.ori   r5, r5, 0x8800
    l.ori   r6, r0, 0x1123
    l.mtspr r0, r5, 0x885c            # PLL1 = 144 MHz
    l.mtspr r0, r6, 0x8858
    WAIT_TURNS 500
.endm

# UART on PA7 at 115200 (uart.md, "To set it up"). Uses r3, r4.
.macro UART_INIT
    SETSPR  0x8340, 0x00c0            # output selector 2 = 6: PA7
    SETBITS 0x8100, 0x80              # PA7 to the peripheral
    CLRBITS 0x8040, 0x80              # PA7 direction: output
    SETSPR  0x9084, 1249
    SETSPR  0x908c, 0x0030
    SETSPR  0x9080, 0x0010
.endm

# A program's pin, as gpio.md says: bank b (0 = A .. 4 = E), bit, level (0 or 1).
# Uses r3, r4. Level first, then the direction.
.macro PIN_OUT b, bit, lvl
    SETBITS 0x8380+4*\b, 1<<\bit      # in use
    CLRBITS 0x8100+4*\b, 1<<\bit      # not a peripheral's
    CLRBITS 0x8140+4*\b, 1<<\bit
    .if \lvl
    SETBITS 0x8000+4*\b, 1<<\bit      # level
    .else
    CLRBITS 0x8000+4*\b, 1<<\bit
    .endif
    CLRBITS 0x8040+4*\b, 1<<\bit      # direction: output (1 is input)
    CLRBITS 0x81c0+4*\b, 1<<\bit      # forces off
    CLRBITS 0x8200+4*\b, 1<<\bit
    CLRBITS 0x8080+4*\b, 1<<\bit      # pulls off
    CLRBITS 0x80c0+4*\b, 1<<\bit
.endm

# Routines. Call with l.jal; they return with l.jr r9.
uart_puts:                             # r7: address of a NUL-terminated string
    l.lbz   r3, 0(r7)
    l.sfeqi r3, 0
    l.bf    1f
    l.nop
    l.mtspr r0, r3, 0x9088            # send the byte
2:  l.mfspr r4, r0, 0x908c            # wait for "a byte has gone" (bit 1)
    l.andi  r4, r4, 2
    l.sfeqi r4, 0
    l.bf    2b
    l.nop
    l.ori   r4, r0, 1
    l.mtspr r0, r4, 0x908c            # acknowledge it
    l.addi  r7, r7, 1
    l.j     uart_puts
    l.nop
1:  l.jr    r9
    l.nop

uart_hex:                              # r3: a 32-bit number, as 8 hex digits
    l.addi  r1, r1, -8
    l.sw    0(r1), r9
    l.sw    4(r1), r7
    l.ori   r5, r0, 28                 # shift of the top digit
    l.ori   r6, r0, 8                  # digits left
3:  l.srl   r4, r3, r5
    l.andi  r4, r4, 0xf
    l.movhi r7, hi(hexdigits)
    l.ori   r7, r7, lo(hexdigits)
    l.add   r7, r7, r4
    l.lbz   r4, 0(r7)
    l.mtspr r0, r4, 0x9088
4:  l.mfspr r4, r0, 0x908c
    l.andi  r4, r4, 2
    l.sfeqi r4, 0
    l.bf    4b
    l.nop
    l.ori   r4, r0, 1
    l.mtspr r0, r4, 0x908c
    l.addi  r5, r5, -4
    l.addi  r6, r6, -1
    l.sfnei r6, 0
    l.bf    3b
    l.nop
    l.lwz   r7, 4(r1)
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 8
    l.jr    r9
    l.nop

# delay_ms: r3 milliseconds, by timer 0 (32768 Hz, wraps every 16384). Needs
# timer 0 running (timer0_start). Uses r3..r8.
delay_ms:
    l.movhi r4, 0
    l.ori   r4, r0, 32768
    l.mul   r4, r4, r3                 # ticks = ms * 32768 / 1000
    l.ori   r5, r0, 1000
    l.divu  r4, r4, r5
    l.mfspr r6, r0, 0x9804
    l.andi  r6, r6, 0x3fff             # start
5:  l.mfspr r7, r0, 0x9804
    l.andi  r7, r7, 0x3fff
    l.sub   r8, r7, r6
    l.andi  r8, r8, 0x3fff             # elapsed, modulo 16384
    l.sfltu r8, r4
    l.bf    5b
    l.nop
    l.jr    r9
    l.nop

# timer0_start: the time base of delay_ms (timers.md "To start it", clocks-power.md).
timer0_start:
    CLRBITS 0x8840, 0x400              # timer 0 gate (bit 10)
    SETBITS 0x8848, 0x01000000         # the 32768 Hz oscillator (bit 24)
    SETSPR  0x9800, 0x700
    SETSPR  0x9808, 0x3fff
    SETSPR  0x9804, 0
    SETBITS 0x9800, 0x1
    l.jr    r9
    l.nop

    .section .bytes, "a"
hexdigits: .ascii "0123456789abcdef"
    .byte 0
    .balign 4
    .text
