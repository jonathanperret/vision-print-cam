# The flag word of the sensors-jpeg tests (r24, read from 0x3800 by each program:
# --ram 3800:FILE with the word little endian). Each bit makes one mistake on purpose;
# 0 is the page's way. Not every program reads every bit.
    .set F_NOPINS,    0x001           # I2C pins not set up (i2c.md, gpio.md)
    .set F_NOENABLE,  0x002           # I2C control bit 7 not set
    .set F_NOSTOP,    0x004           # no stop after a write
    .set F_NOSTOP2,   0x008           # no stop between the halves of a read
    .set F_NOCLOCK,   0x010           # sensor clock on PD10 not started
    .set F_NOSEL0,    0x020           # selector 0 (the sensors' supply) never on
    .set F_SHORT,     0x040           # wait 100 ms, not 525, for the supply
    .set F_NOCACHE1,  0x080           # capture: no drop of the buffer's lines before
    .set F_NOGATE,    0x100           # capture: clock gate 27 left closed
    .set F_TIMING,    0x200           # capture: timing register 1d set to 0 after the table
    .set F_TIMING08,  0x400           # capture: timing register 08 set to 0 after the table

    .set F_NO0C0A4,   0x002           # encode: the writes to 0xc0a4 left out (jpeg.md, Encode)
    .set F_NOBITS2829, 0x004          # encode: 0xc014 without bits 29:28

# IFFLAG mask, label: branch to label when the bit(s) are set in r24. Uses r4.
.macro IFFLAG mask, label
    l.andi  r4, r24, \mask
    l.sfnei r4, 0
    l.bf    \label
    l.nop
.endm

# IFNOTFLAG mask, label: branch when none of the bits is set. Uses r4.
.macro IFNOTFLAG mask, label
    l.andi  r4, r24, \mask
    l.sfeqi r4, 0
    l.bf    \label
    l.nop
.endm
