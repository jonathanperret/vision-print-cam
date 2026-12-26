# MISTAKE TEST, from 14-flash-id-read.S: the flash pins are not set up or routed (spi-flash.md set-up step 2 left out). gpio.md says a peripheral's pins must be marked in 0x8100 and its selector set (selector 5 = 1); it does not say what the controller reads then.
# The SPI flash: set up the controller (docs/hardware/soc/spi-flash.md, "Set-up"),
# read the JEDEC identity (9f; camera/flash.md: 5e 40 15 on this project's camera)
# and 512 bytes from address 0 (03), into RAM at 0x2000. Then prints the identity,
# the first words read, and how many waits timed out (r13). The bytes are checked
# against the flash image the emulator was given (--flash), by a script.
    .nodelay
    .include "vpc.inc"
    .set KF_NO_PINS, 1
    .include "kf-flash.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP
    CLOCK_144
    UART_INIT
    l.ori   r13, r0, 0                # waits that timed out
    l.jal   flash_setup
    l.nop
    l.movhi r7, hi(msg_id)
    l.ori   r7, r7, lo(msg_id)
    l.jal   uart_puts
    l.nop
    # identity: 9f, then three bytes
    l.jal   flash_select
    l.nop
    l.ori   r3, r0, 0x9f
    l.jal   flash_put
    l.nop
    l.ori   r10, r0, 0
    l.ori   r11, r0, 3
id:
    l.jal   flash_get
    l.nop
    l.slli  r10, r10, 8
    l.or    r10, r10, r3
    l.addi  r11, r11, -1
    l.sfnei r11, 0
    l.bf    id
    l.nop
    l.jal   flash_deselect
    l.nop
    l.or    r3, r10, r0
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_nl)
    l.ori   r7, r7, lo(msg_nl)
    l.jal   uart_puts
    l.nop
    # 512 bytes from address 0: 03, then three address bytes of 0
    l.jal   flash_select
    l.nop
    l.ori   r3, r0, 0x03
    l.jal   flash_put
    l.nop
    l.ori   r3, r0, 0
    l.jal   flash_put
    l.nop
    l.jal   flash_put
    l.nop
    l.jal   flash_put
    l.nop
    l.movhi r12, 0
    l.ori   r12, r12, 0x2000          # buffer
    l.ori   r11, r0, 512
rd:
    l.jal   flash_get
    l.nop
    l.sb    0(r12), r3
    l.addi  r12, r12, 1
    l.addi  r11, r11, -1
    l.sfnei r11, 0
    l.bf    rd
    l.nop
    l.jal   flash_deselect
    l.nop
    # print the first 16 bytes read, four words
    l.movhi r12, 0
    l.ori   r12, r12, 0x2000
    l.ori   r11, r0, 4
pr:
    l.lwz   r3, 0(r12)
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_sp)
    l.ori   r7, r7, lo(msg_sp)
    l.jal   uart_puts
    l.nop
    l.addi  r12, r12, 4
    l.addi  r11, r11, -1
    l.sfnei r11, 0
    l.bf    pr
    l.nop
    l.movhi r7, hi(msg_nl)
    l.ori   r7, r7, lo(msg_nl)
    l.jal   uart_puts
    l.nop
    l.movhi r7, hi(msg_to)
    l.ori   r7, r7, lo(msg_to)
    l.jal   uart_puts
    l.nop
    l.or    r3, r13, r0
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_nl)
    l.ori   r7, r7, lo(msg_nl)
    l.jal   uart_puts
    l.nop
hang:
    l.j     hang
    l.nop

    .section .bytes, "a"
msg_id:  .asciz "flash identity: "
msg_sp:  .asciz " "
msg_nl:  .asciz "\n"
msg_to:  .asciz "timed-out waits: "
