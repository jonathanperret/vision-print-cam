# MISTAKE test (board.md "What must not be done"; printer.md "Traps"): the head's supply PB6 is
# switched on while the strobe PA9 is high. PA9 is raised with the supply on (allowed), the supply
# is switched off (not judged), then switched on again while PA9 is still high (the break).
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
    PIN_OUT 0, 9, 0                    # PA9 low first
    PIN_OUT 1, 6, 0                    # PB6 low
    SETBITS 0x8004, 0x40               # PB6 on (PA9 low: allowed)
    SETBITS 0x8000, 0x200              # PA9 high (supply on: allowed)
    CLRBITS 0x8004, 0x40               # PB6 off, PA9 still high (not judged)
    PUTS    msg_break
    SETBITS 0x8004, 0x40               # PB6 on while PA9 is high: the break
    PUTS    msg_survived
9:  l.j     9b
    l.nop

    .section .bytes, "a"
msg_start:    .asciz "print head: supply on while the strobe is high (mistake test)\n"
msg_break:    .asciz "PB6 on with PA9 high\n"
msg_survived: .asciz "the emulator let it through\n"
