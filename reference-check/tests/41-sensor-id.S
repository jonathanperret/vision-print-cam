# The image sensor, as docs/hardware/camera/sensors.md "Start" gives it: supplies
# (power.md steps 1 to 9), index 0's power-down line, the clock, the ID on page 0,
# selector 0 at level 0e, the clock at 24 MHz, then the 349 pairs of the table.
# Then the table's result is read back: page 1 register 18 (40) and page 0 register 1d (25).
# Flag word at 0x3800 (--ram 3800:FILE, little endian; bits in lib/sj-flags.inc):
# 0x40 short wait (100 ms, not 525); 0x10 no clock on PD10; 0x20 selector 0 never on.
    .nodelay
    .include "vpc.inc"
    .include "ram.inc"
    .include "pm.inc"
    .include "sj-flags.inc"
    .include "sj-i2c.inc"
    .include "sj-sensor.inc"
    .include "sj-report.inc"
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
    l.lwz   r24, 0(r24)
    l.ori   r28, r0, 0                # failed checks
    l.movhi r7, hi(msg_1)
    l.ori   r7, r7, lo(msg_1)
    l.jal   uart_puts
    l.nop

    l.jal   sj_supplies               # power.md steps 1-9; selector 0 on, then the wait
    l.nop
    I2C_PINS
    l.jal   sj_index0                 # sensors.md steps 2 and 3
    l.nop

    # step 4: the ID, register 1 of page 0 (no page written first: the page is taken as 0)
    l.ori   r3, r0, 0x42
    l.ori   r4, r0, 0x01
    l.jal   i2c_read_reg
    l.nop
    l.movhi r7, hi(msg_id)
    l.ori   r7, r7, lo(msg_id)
    l.jal   sj_show
    l.nop
    l.sfeqi r3, 0x39
    l.bf    1f
    l.nop
    l.addi  r28, r28, 1
1:  l.nop

    # step 5: selector 0 at level 0e, then the clock at 24 MHz (0x0b)
    CLRBITS 0x8868, 0x1f
    SETBITS 0x8868, 0x0e
    l.ori   r3, r0, 1
    l.jal   sj_wait_ms
    l.nop
    l.ori   r3, r0, 0x0b
    l.jal   sj_clock
    l.nop

    # step 6: the table (lib/sj-sensor.inc, sj_table_write)
    l.jal   sj_table_write
    l.nop
    l.movhi r7, hi(msg_tab)
    l.ori   r7, r7, lo(msg_tab)
    l.jal   sj_show
    l.nop
    l.sfeqi r3, 0
    l.bf    3f
    l.nop
    l.addi  r28, r28, 1
3:
    # read back: page 1 register 18 (want 40), then page 0 register 1d (want 25)
    l.ori   r3, r0, 0x42
    l.ori   r4, r0, 0xfd
    l.ori   r5, r0, 1
    l.jal   i2c_write_reg
    l.nop
    l.ori   r3, r0, 0x42
    l.ori   r4, r0, 0x18
    l.jal   i2c_read_reg
    l.nop
    l.movhi r7, hi(msg_p1)
    l.ori   r7, r7, lo(msg_p1)
    l.jal   sj_show
    l.nop
    l.sfeqi r3, 0x40
    l.bf    5f
    l.nop
    l.addi  r28, r28, 1
5:  l.ori   r3, r0, 0x42
    l.ori   r4, r0, 0xfd
    l.ori   r5, r0, 0
    l.jal   i2c_write_reg
    l.nop
    l.ori   r3, r0, 0x42
    l.ori   r4, r0, 0x1d
    l.jal   i2c_read_reg
    l.nop
    l.movhi r7, hi(msg_p0)
    l.ori   r7, r7, lo(msg_p0)
    l.jal   sj_show
    l.nop
    l.sfeqi r3, 0x25
    l.bf    6f
    l.nop
    l.addi  r28, r28, 1
6:  l.sfeqi r28, 0
    l.bf    8f
    l.nop
    l.movhi r7, hi(msg_fail)
    l.ori   r7, r7, lo(msg_fail)
    l.j     9f
    l.nop
8:  l.movhi r7, hi(msg_pass)
    l.ori   r7, r7, lo(msg_pass)
9:  l.jal   uart_puts
    l.nop
10: l.j     10b
    l.nop

    .section .bytes, "a"
msg_1:   .asciz "sensor 0: supplies, index 0, ID, table (flags 0x40, 0x10, 0x20 are mistakes)\n"
msg_id:  .asciz "ID, page 0 register 01 (want 39): "
msg_tab: .asciz "table: pairs not acknowledged (want 0): "
msg_p1:  .asciz "page 1 register 18 after the table (want 40): "
msg_p0:  .asciz "page 0 register 1d after the table (want 25): "
msg_pass: .asciz "PASS\n"
msg_fail: .asciz "FAIL\n"
    .include "sj-table.inc"
    .text
