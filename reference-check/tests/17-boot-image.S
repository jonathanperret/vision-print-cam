# A program for a boot image: built at 0x400 (on-chip RAM), entered by the BootROM
# from a flash or a card whose header asks for it (docs/hardware/soc/boot.md, "The
# header"; soc/programs.md, "From the flash" and "From a memory card"). It secures the
# supplies first (camera/power.md: "before anything that takes time"), then prints a
# line over the UART and stops. The image is made by a script outside the repository
# (its header is the one boot.md gives, "Here" column).
    .nodelay
    .include "vpc.inc"
    .include "pm.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP                        # stack 0x4e00, interrupts off, watchdog stopped, USB detached
    l.jal   pm_on                     # the supplies (power.md, "Turning on", steps 1 to 7)
    l.nop
    CLOCK_144
    UART_INIT
    l.movhi r7, hi(msg)
    l.ori   r7, r7, lo(msg)
    l.jal   uart_puts
    l.nop
hang:
    l.j     hang
    l.nop

    .section .bytes, "a"
msg: .asciz "boot image 17: the program runs from its header's place\n"
