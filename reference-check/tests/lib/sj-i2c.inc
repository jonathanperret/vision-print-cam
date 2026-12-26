# The first I2C controller, as docs/hardware/soc/i2c.md gives it (the pins as
# gpio.md and board.md give them). Routines: call with l.jal, return with l.jr r9.
# They use r3..r6 and the stack. r24 is the test's flag word (bits in sj-flags.inc):
# F_NOPINS, F_NOENABLE, F_NOSTOP, F_NOSTOP2 leave out what the page says, on purpose.

# I2C_PINS: PD13 clock (output), PD15 data (input, as the page says), pulls up.
# Not run with F_NOPINS (see 40-i2c-register.S).
.macro I2C_PINS
    SETBITS 0x838c, 0xa000            # in use: PD13, PD15 (gpio.md, a peripheral's pin)
    SETBITS 0x810c, 0xa000            # peripheral
    SETBITS 0x800c, 0xa000            # level high (idle bus)
    CLRBITS 0x804c, 0x2000            # PD13 an output
    SETBITS 0x804c, 0x8000            # PD15 an input
    SETBITS 0x808c, 0xa000            # pull-ups on
    CLRBITS 0x80cc, 0xa000            # pull-downs off
    CLRBITS 0x8348, 0x7               # selector 18 (bits 2:0) = 3: I2C on PD13, PD15
    SETBITS 0x8348, 0x3
.endm

# i2c_init: divider 143 (200 kHz at 144 MHz), control bit 7 on. Uses r3, r4, r9.
i2c_init:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    SETSPR  0x9090, 143
    IFFLAG  F_NOENABLE, 1f
    SETSPR  0x9094, 0x80              # control: bit 7 on
1:  l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9
    l.nop

# i2c_wait: wait for bit 0 (done) of the status 0x90a4, at most about 16k polls.
# Returns r3 = 0 when done, 0x100 when not. Uses r3, r5.
i2c_wait:
    l.movhi r5, 0
    l.ori   r5, r5, 0x4000
1:  l.mfspr r3, r0, 0x90a4
    l.andi  r3, r3, 1
    l.sfnei r3, 0
    l.bf    2f
    l.nop
    l.addi  r5, r5, -1
    l.sfnei r5, 0
    l.bf    1b
    l.nop
    l.ori   r3, r0, 0x100             # no answer in time
    l.jr    r9
    l.nop
2:  l.ori   r3, r0, 0
    l.jr    r9
    l.nop

# i2c_put: r3 = a byte. Sends it (command 10), waits, acknowledges the end (command 1).
# Returns r3 = 0 when the device acknowledged, 0x80 when it did not, 0x100 when
# no answer came in time. Uses r3..r5, r9.
i2c_put:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    l.mtspr r0, r3, 0x909c            # byte to send
    l.ori   r3, r0, 0x10              # command: send
    l.mtspr r0, r3, 0x90a0
    l.jal   i2c_wait
    l.nop
    l.sfnei r3, 0
    l.bf    9f                        # no answer: that is the result
    l.nop
    l.ori   r3, r0, 1                 # command: acknowledge the end
    l.mtspr r0, r3, 0x90a0
    l.mfspr r3, r0, 0x90a4            # bit 7: the other side did not acknowledge
    l.andi  r3, r3, 0x80
9:  l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9
    l.nop

# i2c_stop: command 40, then wait. Returns r3 as i2c_wait does. Uses r3..r5, r9.
i2c_stop:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    l.ori   r3, r0, 0x40
    l.mtspr r0, r3, 0x90a0
    l.jal   i2c_wait
    l.nop
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9
    l.nop

# i2c_write_reg: r3 = device's write address, r4 = register, r5 = value.
# start; address, register, value; stop (flag 3: no stop).
# Returns r3 = 0 when all three were acknowledged, else the error of the first failure.
i2c_write_reg:
    l.addi  r1, r1, -16
    l.sw    0(r1), r9
    l.sw    4(r1), r3
    l.sw    8(r1), r4
    l.sw    12(r1), r5
    l.ori   r3, r0, 0x80              # command: start
    l.mtspr r0, r3, 0x90a0
    l.lwz   r3, 4(r1)
    l.jal   i2c_put
    l.nop
    l.sfnei r3, 0
    l.bf    8f
    l.nop
    l.lwz   r3, 8(r1)
    l.jal   i2c_put
    l.nop
    l.sfnei r3, 0
    l.bf    8f
    l.nop
    l.lwz   r3, 12(r1)
    l.jal   i2c_put
    l.nop
8:  l.sw    4(r1), r3                 # keep the result across the stop
    IFFLAG  F_NOSTOP, 7f
    l.jal   i2c_stop
    l.nop
7:  l.lwz   r3, 4(r1)
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 16
    l.jr    r9
    l.nop

# i2c_read_reg: r3 = device's write address, r4 = register.
# start, address, register, stop; start, address + 1, command 28 (receive, answer
# "no more"), wait, read 0x9098, stop. Returns r3 = the byte, or 0x1000 | error.
# Uses r3..r9 and the stack.
i2c_read_reg:
    l.addi  r1, r1, -16
    l.sw    0(r1), r9
    l.sw    4(r1), r3                 # device write address
    l.sw    8(r1), r4                 # register
    l.ori   r3, r0, 0x80
    l.mtspr r0, r3, 0x90a0            # start
    l.lwz   r3, 4(r1)
    l.jal   i2c_put
    l.nop
    l.sfnei r3, 0
    l.bf    5f
    l.nop
    l.lwz   r3, 8(r1)
    l.jal   i2c_put
    l.nop
    l.sfnei r3, 0
    l.bf    5f
    l.nop
    IFFLAG  F_NOSTOP2, 6f
    l.jal   i2c_stop                  # the stop between the halves
    l.nop
6:  l.ori   r3, r0, 0x80
    l.mtspr r0, r3, 0x90a0            # start again
    l.lwz   r3, 4(r1)
    l.ori   r3, r3, 1                 # address + 1: a read
    l.jal   i2c_put
    l.nop
    l.sfnei r3, 0
    l.bf    5f
    l.nop
    l.ori   r3, r0, 0x28              # command: receive, then "no more"
    l.mtspr r0, r3, 0x90a0
    l.jal   i2c_wait
    l.nop
    l.sfnei r3, 0
    l.bf    5f
    l.nop
    l.mfspr r3, r0, 0x9098            # the byte
    l.sw    12(r1), r3
    l.jal   i2c_stop
    l.nop
    l.lwz   r3, 12(r1)
    l.j     9f
    l.nop
5:  l.sw    12(r1), r3                # the error
    l.jal   i2c_stop
    l.nop
    l.lwz   r3, 12(r1)
    l.ori   r3, r3, 0x1000
9:  l.lwz   r9, 0(r1)
    l.addi  r1, r1, 16
    l.jr    r9
    l.nop
