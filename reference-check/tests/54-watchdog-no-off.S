# MISTAKE test: the watchdog is started before the power-off and never stopped or fed;
# the supplies are not released (no 40 = 02). Expected: the watchdog restarts the chip.
# The lamp (PB0), the blue status LED (PA7, taken back from the UART), and turning off
# (power.md, "Lamp and status LED", "Turning off"; board.md for the pins).
# The camera is kept on by pm_on; then the lamp blinks, and the power chip is told to switch off.
    .nodelay
    .include "vpc.inc"
    .include "pm.inc"
    .include "pup-util.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP
    CLOCK_144
    UART_INIT
    l.jal   timer0_start
    l.nop
    l.jal   pm_on
    l.nop
    PUTS    msg_start
    # MISTAKE: the watchdog left running (1.82 s, selector 5), and never fed below
    SETSPR  0x880c, 0x50005

    # PA7 leaves the UART: selector 2 = 0 (bits 9:5 of 0x8340), then a plain output (gpio.md)
    CLRBITS 0x8340, 0x3e0
    PIN_OUT 0, 7, 0                    # blue LED: low (unlit)
    PIN_OUT 1, 0, 1                    # lamp PB0: high (lit)
    DELAY_S 1

    # the blue LED blinks five times, 200 ms each way
    l.ori   r20, r0, 5
2:  SETBITS 0x8000, 0x80               # PA7 high: lit
    l.ori   r3, r0, 200
    l.jal   delay_ms
    l.nop
    CLRBITS 0x8000, 0x80               # PA7 low
    l.ori   r3, r0, 200
    l.jal   delay_ms
    l.nop
    l.addi  r20, r20, -1
    l.sfnei r20, 0
    l.bf    2b
    l.nop
    PUTS    msg_blink_done

    # the lamp: read back its level (bank B, PB0 at 0x8004)
    l.mfspr r3, r0, 0x8004
    l.andi  r3, r3, 1
    PUTHEX  r3
    PUTS    msg_nl
    DELAY_S 1

    # turning off (power.md): backlight off (54 bit 6), 54 bit 5 clear, 44 = 10, 42 = e0, 40 = 02
    PUTS    msg_off
    CLRBITS 0x8004, 0x1                # lamp off (not in the page's list; done first here)
    l.ori   r3, r0, 0x54
    l.jal   pm_read
    l.nop
    l.andi  r4, r3, 0xbf               # backlight off
    l.ori   r3, r0, 0x54
    l.jal   pm_write
    l.nop
    l.ori   r3, r0, 0x54
    l.jal   pm_read
    l.nop
    l.andi  r4, r3, 0xdf               # bit 5 clear
    l.ori   r3, r0, 0x54
    l.jal   pm_write
    l.nop
    l.ori   r3, r0, 0x44
    l.ori   r4, r0, 0x10
    l.jal   pm_write
    l.nop
    l.ori   r3, r0, 0x42
    l.ori   r4, r0, 0xe0
    l.jal   pm_write
    l.nop
    PUTS    msg_last
    # still running: the camera should be dark, the loop goes on
9:  l.j     9b
    l.nop

    .section .bytes, "a"
msg_start:     .asciz "watchdog mistake test\n"
msg_blink_done: .asciz "blink done\n"
msg_off:       .asciz "turning off\n"
msg_last:      .asciz "no 40 = 02 written: the camera should stay on\n"
msg_nl:        .asciz "\n"
