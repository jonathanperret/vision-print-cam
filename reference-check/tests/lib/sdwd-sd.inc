# SD card helpers for the tests 20..24 (group sd-watchdog-exceptions), written from
# docs/hardware/soc/sd.md, with the pins from gpio.md and board.md.
# Routines: call with l.jal, return with l.jr r9. Arguments are in r3..r5 and
# the reply in r3 (see each routine). They use r3..r8; r9 is saved on the stack.
# Needs vpc.inc (SETSPR, SETBITS, CLRBITS, WAIT_TURNS, uart_*).
#
#   SDWD_SETUP gate=1, pins=1, ctl=1    the set-up of sd.md, step by step (1 = do it)
#   sdwd_init                           the card's start (CMD0 .. CMD16); r3 = 0, or the step that failed
#   sdwd_cmd                            one command (sd.md, "A command")
#   sdwd_read                           one sector (sd.md, "Reading sectors")
#   sdwd_write                          one sector (sd.md, "Writing")
#   sdwd_show                           r7 = message, r3 = value: prints both and a newline
#
# Assumptions, each written in the notes: the pin roles (PA0 clock, PA2 command,
# PA1 data) are not on the page; PA0 is set as an output.

.macro SDWD_SETUP gate=1, pins=1, ctl=1
    .if \gate
    CLRBITS 0x8840, 0x400000          # clock gate of the SD card: bit 22 (clocks-power.md)
    .endif
    SETBITS 0x9280, 0x1000            # bit 12 (sd.md, set-up)
    .if \pins
    SETBITS 0x8344, 0x10000           # selector 7 = 1: PA0, PA1, PA2 (gpio.md)
    SETBITS 0x8380, 0x7               # in use (gpio.md, a peripheral's pin)
    SETBITS 0x8100, 0x7               # the peripheral's
    SETBITS 0x8080, 0x7               # pull-ups (sd.md)
    CLRBITS 0x8000, 0x4               # PA2 low
    SETBITS 0x8040, 0x2               # PA1 input
    CLRBITS 0x8040, 0x5               # PA0 and PA2 outputs (assumed for PA0)
    .endif
    .if \ctl
    SETSPR  0x9880, 0
    SETSPR  0x9880, 0x42              # sd.md: "0x9880 = 0, then 42"
    SETSPR  0x9888, 239               # 144 MHz / 240 = 600 kHz
    SETSPR  0x9884, 0
    SETBITS 0x9880, 0x1               # controller on
    .else
    SETSPR  0x9880, 0x42
    SETSPR  0x9888, 239
    SETSPR  0x9884, 0
    .endif
    WAIT_TURNS 5000
.endm

# SDWD_WAIT bit, fail: wait until bit `bit` of 0x9880 is set, at most about 10^6 turns,
# else jump to the label `fail`. Uses r6, r7.
.macro SDWD_WAIT bit, fail
    l.movhi r7, 0x0010
1:  l.mfspr r6, r0, 0x9880
    l.srli  r6, r6, \bit
    l.andi  r6, r6, 1
    l.sfnei r6, 0
    l.bf    2f
    l.nop
    l.addi  r7, r7, -1
    l.sfnei r7, 0
    l.bf    1b
    l.nop
    l.j     \fail
    l.nop
2:
.endm

# sdwd_cmd: r3 = command number, r4 = argument, r5 = reply kind (1 short, 2 none,
# 3 long, 5 short and wait for the card). Returns r3 = the short reply (0x989c),
# r4 = 0 answered, 1 no reply (bit 19), 2 no end (about 10^5 turns of a loop).
sdwd_cmd:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    l.ori   r6, r3, 0x40
    l.mtspr r0, r6, 0x9898            # step 1: command + 40
    l.mtspr r0, r4, 0x989c            #         argument
    l.movhi r6, 0x2
    l.mtspr r0, r6, 0x9884            # step 2: acknowledge bit 17 (command done)
    l.ori   r6, r0, 0x2000
    l.mtspr r0, r6, 0x988c            #         long replies go to 0x2000
    l.mtspr r0, r5, 0x9884            # step 3: the kind of reply: it goes
    l.movhi r7, 0x0001
1:  l.mfspr r6, r0, 0x9880            # step 4: wait for bit 17, or bit 19
    l.srli  r8, r6, 19
    l.andi  r8, r8, 1
    l.sfnei r8, 0
    l.bf    3f
    l.nop
    l.srli  r8, r6, 17
    l.andi  r8, r8, 1
    l.sfnei r8, 0
    l.bf    2f
    l.nop
    l.addi  r7, r7, -1
    l.sfnei r7, 0
    l.bf    1b
    l.nop
    l.ori   r4, r0, 2
    l.j     4f
    l.nop
2:  l.mfspr r3, r0, 0x989c            # the reply
    l.movhi r6, 0x2
    l.mtspr r0, r6, 0x9884            # acknowledge bit 17
    l.ori   r4, r0, 0
    l.j     4f
    l.nop
3:  l.movhi r6, 0x2
    l.mtspr r0, r6, 0x9884            # no reply: bit 17 acknowledged as well
    l.ori   r4, r0, 1
4:  l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9
    l.nop

# sdwd_init: the card's start. Returns r3 = 0 when all steps were answered, else
# the number of the step that was not (1 CMD0 .. 9 CMD16).
sdwd_init:
    l.addi  r1, r1, -8
    l.sw    0(r1), r9
    l.sw    4(r1), r10
    l.ori   r3, r0, 0
    l.ori   r4, r0, 0
    l.ori   r5, r0, 2                 # CMD0, no reply
    l.jal   sdwd_cmd
    l.nop
    l.ori   r3, r0, 8                 # CMD8 with 1aa: the reply repeats it
    l.ori   r4, r0, 0x1aa
    l.ori   r5, r0, 1
    l.jal   sdwd_cmd
    l.nop
    l.sfnei r4, 0
    l.bf    fail1
    l.nop
    l.sfnei r3, 0x1aa
    l.bf    fail2
    l.nop
    l.ori   r10, r0, 100              # ACMD41 until bit 31 of the reply
5:  l.ori   r3, r0, 55                # CMD55, arg 0
    l.ori   r4, r0, 0
    l.ori   r5, r0, 1
    l.jal   sdwd_cmd
    l.nop
    l.sfnei r4, 0
    l.bf    fail3
    l.nop
    l.ori   r3, r0, 41                # CMD41 (ACMD41): 40ff8000, host capacity bit
    l.movhi r4, 0x40ff
    l.ori   r4, r4, 0x8000
    l.ori   r5, r0, 1
    l.jal   sdwd_cmd
    l.nop
    l.sfnei r4, 0
    l.bf    fail4
    l.nop
    l.srli  r6, r3, 31
    l.sfnei r6, 0
    l.bf    6f
    l.nop
    l.addi  r10, r10, -1
    l.sfnei r10, 0
    l.bf    5b
    l.nop
    l.j     fail4
    l.nop
6:  l.ori   r3, r0, 2                 # CMD2: CID, long reply
    l.ori   r4, r0, 0
    l.ori   r5, r0, 3
    l.jal   sdwd_cmd
    l.nop
    l.sfnei r4, 0
    l.bf    fail5
    l.nop
    l.ori   r3, r0, 3                 # CMD3: relative address
    l.ori   r4, r0, 0
    l.ori   r5, r0, 1
    l.jal   sdwd_cmd
    l.nop
    l.sfnei r4, 0
    l.bf    fail6
    l.nop
    l.movhi r10, 0xffff               # keep the RCA in the top half of r10 (0xffff0000 mask)
    l.and   r10, r3, r10
    l.ori   r3, r0, 9                 # CMD9: CSD, long reply
    l.or    r4, r10, r0
    l.ori   r5, r0, 3
    l.jal   sdwd_cmd
    l.nop
    l.sfnei r4, 0
    l.bf    fail7
    l.nop
    l.ori   r3, r0, 7                 # CMD7: select the card, R1b (wait while busy)
    l.or    r4, r10, r0
    l.ori   r5, r0, 5
    l.jal   sdwd_cmd
    l.nop
    l.sfnei r4, 0
    l.bf    fail8
    l.nop
    l.ori   r3, r0, 16                # CMD16: block length 512
    l.ori   r4, r0, 512
    l.ori   r5, r0, 1
    l.jal   sdwd_cmd
    l.nop
    l.sfnei r4, 0
    l.bf    fail9
    l.nop
    l.ori   r3, r0, 0
    l.j     done
    l.nop
fail1:  l.ori r3, r0, 1
        l.j done
        l.nop
fail2:  l.ori r3, r0, 2
        l.j done
        l.nop
fail3:  l.ori r3, r0, 3
        l.j done
        l.nop
fail4:  l.ori r3, r0, 4
        l.j done
        l.nop
fail5:  l.ori r3, r0, 5
        l.j done
        l.nop
fail6:  l.ori r3, r0, 6
        l.j done
        l.nop
fail7:  l.ori r3, r0, 7
        l.j done
        l.nop
fail8:  l.ori r3, r0, 8
        l.j done
        l.nop
fail9:  l.ori r3, r0, 9
done:
    l.lwz   r10, 4(r1)
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 8
    l.jr    r9
    l.nop

# sdwd_read: r3 = block, r4 = buffer (on-chip RAM: not cached, so no cache step).
# Returns r4 = 0 done, 1 command not answered, 2 command no end, 3 data error (bit 16),
# 4 data not done (about 10^6 turns).
sdwd_read:
    l.addi  r1, r1, -16
    l.sw    0(r1), r9
    l.sw    4(r1), r3
    l.sw    8(r1), r4
    l.movhi r6, 0x0000
    l.ori   r6, r0, 0x8000
    l.mtspr r0, r6, 0x9884            # acknowledge bit 15 (data done)
    l.lwz   r6, 8(r1)
    l.mtspr r0, r6, 0x9890            # DMA address
    l.ori   r6, r0, 512
    l.mtspr r0, r6, 0x9894            # bytes
    l.ori   r6, r0, 0x10
    l.mtspr r0, r6, 0x9884            # bit 4: start receiving the data
    l.mfspr r6, r0, 0x9880            # receive: clear bit 1 (read-modify-write, keeps bits 16..31)
    l.movhi r7, 0xffff
    l.ori   r7, r7, 0xfffd
    l.and   r6, r6, r7
    l.mtspr r0, r6, 0x9880
    l.ori   r3, r0, 17                # CMD17, one block
    l.lwz   r4, 4(r1)
    l.ori   r5, r0, 1
    l.jal   sdwd_cmd
    l.nop
    l.sfnei r4, 0
    l.bf    7f
    l.nop
    SDWD_WAIT 15, 8f                  # data done
    l.movhi r6, 0x0000
    l.ori   r6, r0, 0x8000
    l.mtspr r0, r6, 0x9884            # acknowledge
    l.mfspr r6, r0, 0x9880
    l.srli  r6, r6, 16
    l.andi  r6, r6, 1
    l.sfnei r6, 0
    l.bf    9f
    l.nop
    l.ori   r4, r0, 0
    l.j     10f
    l.nop
7:  l.j     10f                       # r4 still holds sdwd_cmd's status (1 or 2)
    l.nop
8:  l.ori   r4, r0, 4
    l.j     10f
    l.nop
9:  l.ori   r4, r0, 3
10: l.lwz   r9, 0(r1)
    l.addi  r1, r1, 16
    l.jr    r9
    l.nop

# sdwd_write: r3 = block, r4 = buffer. The order of sd.md, "Writing": the command, then
# the DMA, wait for data done, look at 22:21 (2 = taken), then set bit 1 and wait for
# bit 20 (ready). Bit 4 is written with the DMA, as for the reading (sd.md does not say).
# Returns r4 = 0 done, 1 command not answered, 2 no end, 3 not taken, 4 data not done,
# 5 card not ready.
sdwd_write:
    l.addi  r1, r1, -16
    l.sw    0(r1), r9
    l.sw    4(r1), r3
    l.sw    8(r1), r4
    l.movhi r6, 0x0000
    l.ori   r6, r0, 0x8000
    l.mtspr r0, r6, 0x9884            # acknowledge bit 15
    l.ori   r3, r0, 24                # CMD24, one block
    l.lwz   r4, 4(r1)
    l.ori   r5, r0, 1
    l.jal   sdwd_cmd
    l.nop
    l.sfnei r4, 0
    l.bf    7f                        # r4 still holds sdwd_cmd's status (1 or 2)
    l.nop
    l.lwz   r6, 8(r1)
    l.mtspr r0, r6, 0x9890            # DMA address
    l.ori   r6, r0, 512
    l.mtspr r0, r6, 0x9894            # bytes
    l.ori   r6, r0, 0x10
    l.mtspr r0, r6, 0x9884            # bit 4
    SDWD_WAIT 15, 8f                  # data done
    l.movhi r6, 0x0000
    l.ori   r6, r0, 0x8000
    l.mtspr r0, r6, 0x9884            # acknowledge bit 15
    l.mfspr r6, r0, 0x9880
    l.srli  r6, r6, 21
    l.andi  r6, r6, 3
    l.sfnei r6, 2
    l.bf    9f
    l.nop
    l.mfspr r6, r0, 0x9880            # set bit 1: send, watch the card busy
    l.ori   r7, r0, 2
    l.or    r6, r6, r7
    l.mtspr r0, r6, 0x9880
    l.movhi r7, 0x0040                # up to about 2 x 10^8 cycles (busy: 207 ms seen)
1:  l.mfspr r6, r0, 0x9880
    l.srli  r6, r6, 20
    l.andi  r6, r6, 1
    l.sfnei r6, 0
    l.bf    2f
    l.nop
    l.addi  r7, r7, -1
    l.sfnei r7, 0
    l.bf    1b
    l.nop
    l.ori   r4, r0, 5
    l.j     10f
    l.nop
2:  l.mfspr r6, r0, 0x9880            # ready: clear bit 1 again
    l.movhi r7, 0xffff
    l.ori   r7, r7, 0xfffd
    l.and   r6, r6, r7
    l.mtspr r0, r6, 0x9880
    l.ori   r4, r0, 0
    l.j     10f
    l.nop
7:  l.j     10f
    l.nop
8:  l.ori   r4, r0, 4
    l.j     10f
    l.nop
9:  l.ori   r4, r0, 3
10: l.lwz   r9, 0(r1)
    l.addi  r1, r1, 16
    l.jr    r9
    l.nop

# sdwd_show: r7 = message (NUL-terminated), r3 = value. Prints both, then a newline.
sdwd_show:
    l.addi  r1, r1, -8
    l.sw    0(r1), r9
    l.sw    4(r1), r3
    l.jal   uart_puts
    l.nop
    l.lwz   r3, 4(r1)
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(sdwd_nl)
    l.ori   r7, r7, lo(sdwd_nl)
    l.jal   uart_puts
    l.nop
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 8
    l.jr    r9
    l.nop

    .section .bytes, "a"
sdwd_nl: .asciz "\n"
    .balign 4
    .text
