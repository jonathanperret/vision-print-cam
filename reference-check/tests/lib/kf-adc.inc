# ADC reading, for the key ladder on channel 3 (docs/hardware/soc/adc.md, "One reading";
# clock gate of the ADC from clocks-power.md; channel 3 is the keys, keys.md).
# Written by the keys-flash group. Uses r3..r7 and the stack; keeps r9 on the stack.
#
# adc_read: r3 = channel; returns r3 = the 10-bit result, or 0xffff when the
# conversion does not end (the wait is counted). Routines are called with l.jal.
#
# Knobs for the mistake tests, given as .set before the .include:
#   KF_GATE_CLOSED  the ADC clock gate is closed (bit 29 of 0x8840 set)
#   KF_NO_SETTLE    no wait after the change of channel
#   KF_NO_BUSY      the result is read at once after the start, without the busy wait

adc_read:
    l.addi  r1, r1, -8
    l.sw    0(r1), r9
    l.sw    4(r1), r3
.ifdef KF_GATE_CLOSED
    SETBITS 0x8840, 0x20000000        # gate closed (bit 29 = 1 stops the clock)
.else
    CLRBITS 0x8840, 0x20000000        # gate open (bit 29 = 0)
.endif
    SETSPR  0x9174, 71                # divider: 144 MHz / (2 * 1 MHz) - 1
    l.lwz   r3, 4(r1)
    l.ori   r5, r3, 0x10              # channel in 3:0, on (bit 4), start (bit 7) still 0
    l.mtspr r0, r5, 0x9170
.ifndef KF_NO_SETTLE
    WAIT_TURNS 200                    # about 11 us: the input settles after a change
.endif
    l.ori   r5, r5, 0x80              # start: a conversion begins when bit 7 goes 0 -> 1
    l.mtspr r0, r5, 0x9170
.ifndef KF_NO_BUSY
    WAIT_TURNS 10                     # bit 6 goes up a few instructions after the start
    l.movhi r6, hi(20000)
    l.ori   r6, r6, lo(20000)
adc_busy:
    l.mfspr r4, r0, 0x9170
    l.andi  r4, r4, 0x40              # busy (bit 6)
    l.sfeqi r4, 0
    l.bf    adc_done
    l.nop
    l.addi  r6, r6, -1
    l.sfnei r6, 0
    l.bf    adc_busy
    l.nop
    l.movhi r3, 0
    l.ori   r3, r3, 0xffff            # never ended
    l.j     adc_out
    l.nop
adc_done:
.endif
    l.mfspr r3, r0, 0x9178
    l.andi  r3, r3, 0x3ff             # result, bits 9:0 (andi clears the rest)
adc_out:
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 8
    l.jr    r9
    l.nop
