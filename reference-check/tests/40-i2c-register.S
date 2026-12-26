# I2C, first controller (docs/hardware/soc/i2c.md): the sensor supply and clock first
# (sensors.md steps 1 to 3), then write a register of the sensor on page 1, read it
# back, read the ID on page 0, and try an address with no device.
# Flag word at 0x3800 (--ram 3800:FILE, little endian; bits in lib/sj-flags.inc):
# 0 as the page says; 1 pins not set up; 2 control enable not set; 4 no stop after
# a write; 8 no stop between the halves of a read; 0x10 no clock on PD10.
    .nodelay
    .include "vpc.inc"
    .include "ram.inc"
    .include "pm.inc"
    .include "sj-flags.inc"
    .include "sj-i2c.inc"
    .include "sj-sensor.inc"
    .include "sj-report.inc"
    .include "sj-table.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP
    CLOCK_144
    UART_INIT
    l.jal   timer0_start
    l.nop
    l.movhi r24, 0
    l.ori   r24, r24, 0x3800
    l.lwz   r24, 0(r24)               # the flag word
    l.ori   r25, r0, 0                # failed checks
    l.movhi r7, hi(msg_1)
    l.ori   r7, r7, lo(msg_1)
    l.jal   uart_puts
    l.nop

    l.jal   sj_supplies               # power.md steps 1-9, 525 ms
    l.nop
    IFFLAG  F_NOPINS, 1f              # the I2C pins (i2c.md, "To set the first up")
    I2C_PINS
1:  l.jal   sj_index0                 # sensors.md steps 2-3: clock, bus, stop
    l.nop

    # A: page 1 (fd = 01), then write register 18 (brightness) = 5a
    l.ori   r3, r0, 0x42
    l.ori   r4, r0, 0xfd
    l.ori   r5, r0, 1
    l.jal   i2c_write_reg
    l.nop
    l.movhi r7, hi(msg_wr1)
    l.ori   r7, r7, lo(msg_wr1)
    l.jal   sj_show
    l.nop
    l.sfnei r3, 0
    l.bf    2f
    l.nop
    l.ori   r3, r0, 0x42
    l.ori   r4, r0, 0x18
    l.ori   r5, r0, 0x5a
    l.jal   i2c_write_reg
    l.nop
    l.sw    0(r1), r3                 # keep the result
    l.movhi r7, hi(msg_wr2)
    l.ori   r7, r7, lo(msg_wr2)
    l.jal   sj_show
    l.nop
    l.lwz   r3, 0(r1)
    l.sfnei r3, 0
    l.bf    2f
    l.nop
    # B: read it back
    l.ori   r3, r0, 0x42
    l.ori   r4, r0, 0x18
    l.jal   i2c_read_reg
    l.nop
    l.movhi r7, hi(msg_rd1)
    l.ori   r7, r7, lo(msg_rd1)
    l.jal   sj_show
    l.nop
    l.sfeqi r3, 0x5a
    l.bf    3f
    l.nop
    l.addi  r25, r25, 1               # not 5a
3:  l.nop
2:  l.nop
    # C: page 0, register 01 = ID (expected 39)
    l.ori   r3, r0, 0x42
    l.ori   r4, r0, 0xfd
    l.ori   r5, r0, 0
    l.jal   i2c_write_reg
    l.nop
    l.ori   r3, r0, 0x42
    l.ori   r4, r0, 0x01
    l.jal   i2c_read_reg
    l.nop
    l.movhi r7, hi(msg_id)
    l.ori   r7, r7, lo(msg_id)
    l.jal   sj_show
    l.nop
    l.sfeqi r3, 0x39
    l.bf    4f
    l.nop
    l.addi  r25, r25, 1
4:  l.nop
    # D: an address with no device: an error must come back (0x80 = not acknowledged)
    l.ori   r3, r0, 0x44
    l.ori   r4, r0, 0x01
    l.jal   i2c_read_reg
    l.nop
    l.movhi r7, hi(msg_nak)
    l.ori   r7, r7, lo(msg_nak)
    l.jal   sj_show
    l.nop
    l.andi  r4, r3, 0x1000
    l.sfnei r4, 0
    l.bf    5f
    l.nop
    l.addi  r25, r25, 1
5:  l.nop

    l.sfeqi r25, 0
    l.bf    6f
    l.nop
    l.movhi r7, hi(msg_fail)
    l.ori   r7, r7, lo(msg_fail)
    l.j     7f
    l.nop
6:  l.movhi r7, hi(msg_pass)
    l.ori   r7, r7, lo(msg_pass)
7:  l.jal   uart_puts
    l.nop
9:  l.j     9b
    l.nop

    .section .bytes, "a"
msg_1:    .asciz "I2C test (sensor on 42, from 0x3800 flag)\n"
msg_wr1:  .asciz "write fd=01 (0 = acknowledged): "
msg_wr2:  .asciz "write 18=5a (0 = acknowledged): "
msg_rd1:  .asciz "read 18 (want 5a): "
msg_id:   .asciz "read ID page 0 (want 39): "
msg_nak:  .asciz "read from 44, no device (want 0x1080 or 0x1100): "
msg_pass: .asciz "PASS\n"
msg_fail: .asciz "FAIL\n"
    .text
