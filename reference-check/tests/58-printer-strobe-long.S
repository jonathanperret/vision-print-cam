# MISTAKE test (printer.md, "Heat": "Put a limit on the pulse"; board.md: "keep pulses on PA9 short"):
# the strobe PA9 is held high for 3 ms with the supply on. The page's own limit is 120 units
# (200 us); the emulator's guard limit is 1 ms (a limit of ours).
    .nodelay
    .include "vpc.inc"
    .include "pm.inc"
    .include "pup-util.inc"
    .include "pup-head.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP
    CLOCK_144
    UART_INIT
    l.jal   timer0_start
    l.nop
    PUTS    msg_start
    l.jal   pm_on
    l.nop
    PIN_OUT 0, 9, 0
    PIN_OUT 1, 6, 1                    # supply on
    SETBITS 0x8000, 0x200              # PA9 high
    WAIT_US 3000                       # 3 ms: far past 200 us
    CLRBITS 0x8000, 0x200
    PUTS    msg_done
9:  l.j     9b
    l.nop

    .section .bytes, "a"
msg_start: .asciz "print head: 3 ms strobe (mistake test)\n"
msg_done:  .asciz "strobe ended\n"
