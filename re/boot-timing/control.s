# Times the BootROM's start from the flash, from inside a running program (apxd.py call). Reads the flash only. Never comes back: it ends in the
# BootROM's reset, so the camera starts from its flash. Then the words at 0x3c00 (on-chip RAM) are the result.
# Code at 0x3500; [0x3bfc] = where the next event goes. An event: timers 0, 1, 2 and the sectors asked for.
    .nodelay
    .text
start:
    l.mfspr r5, r0, 0x18                # no interrupts, no tick
    l.addi  r6, r0, -7
    l.and   r5, r5, r6
    l.mtspr r0, r5, 0x18
    l.mtspr r0, r0, 0x4800
    l.jal   here
here:
    l.addi  r5, r9, body - here
    l.addi  r6, r0, 0x3500
    l.addi  r8, r0, (end - body) / 4
1:  l.lwz   r11, 0(r5)
    l.sw    0(r6), r11
    l.addi  r5, r5, 4
    l.addi  r6, r6, 4
    l.addi  r8, r8, -1
    l.sfnei r8, 0
    l.bf    1b
    l.addi  r6, r0, 0x3500
    l.jr    r6
body:
    l.addi  r5, r0, 0x1800              # both caches off
    l.mfspr r6, r5, 0
    l.andi  r6, r6, 0xfffe
    l.mtspr r5, r6, 0
    l.addi  r5, r0, 0x2000
    l.mfspr r6, r5, 0
    l.andi  r6, r6, 0xfffe
    l.mtspr r5, r6, 0
    l.mtspr r5, r0, 8
    l.addi  r5, r0, 0x3bfc              # the log, empty
    l.addi  r6, r0, 0x3c00
    l.sw    0(r5), r6
    l.addi  r7, r0, 0x3e00
2:  l.sw    0(r6), r0
    l.addi  r6, r6, 4
    l.sfne  r6, r7
    l.bf    2b
    # timer 1 on the 32768 Hz oscillator as timer 0, timer 2 on the CPU's clock / 128; timer 0 goes on
    l.mfspr r6, r0, 0x8840
    l.andi  r5, r6, 0x1c00
    l.xor   r6, r6, r5
    l.mtspr r0, r6, 0x8840
    l.ori   r8, r0, 0xffff
    l.mtspr r0, r0, 0x9810
    l.mtspr r0, r0, 0x9820
    l.mtspr r0, r8, 0x9818
    l.mtspr r0, r8, 0x9828
    l.mtspr r0, r0, 0x9814
    l.mtspr r0, r0, 0x9824
    l.ori   r6, r0, 0x701
    l.mtspr r0, r6, 0x9810
    l.ori   r6, r0, 0x3801
    l.mtspr r0, r6, 0x9820
    l.addi  r5, r0, 0
    l.jal   event                       # 0: at 144 MHz
    # as the ROM's start (0x100300), in its order
    l.mfspr r6, r0, 0x8850
    l.ori   r6, r6, 1
    l.mtspr r0, r6, 0x8850
    l.mfspr r6, r0, 0x8848
    l.addi  r7, r0, -4
    l.and   r6, r6, r7
    l.mtspr r0, r6, 0x8848
    l.addi  r5, r0, 1
    l.jal   event                       # 1: slow
    l.jal   check
    l.jal   ours
    l.jal   ours                        # again, when it reads 721 already: nothing to wait for
    l.jal   check
    l.jal   ours
    l.j     over
# our counter_on (jt5295 clock.rs): 721 is written, then looked at for 131 counts (4 ms), until it reads back. Events: 0x40 what is read first,
# 0x41 it reads 721; 0x4f never in 768 rounds. In the high half of the event the number of rounds.
ours:
    l.ori   r2, r9, 0
    l.mfspr r5, r0, 0x9800
    l.slli  r5, r5, 16
    l.ori   r5, r5, 0x40
    l.jal   event
    l.addi  r3, r0, 0
7:  l.mfspr r6, r0, 0x9800
    l.sfeqi r6, 0x721
    l.bf    9f
    l.addi  r6, r0, 0x721
    l.mtspr r0, r6, 0x9800
    l.addi  r3, r3, 1
    l.movhi r6, 5
    l.ori   r6, r6, 0x3d
    l.mtspr r0, r6, 0x880c
    l.sfeqi r3, 768
    l.bf    9f
    l.mfspr r4, r0, 0x9814
8:  l.mfspr r6, r0, 0x9800
    l.sfeqi r6, 0x721
    l.bf    9f
    l.mfspr r6, r0, 0x9814
    l.sub   r6, r6, r4
    l.andi  r6, r6, 0xffff
    l.sfltui r6, 131
    l.bf    8b
    l.j     7b
9:  l.slli  r5, r3, 16
    l.ori   r5, r5, 0x41
    l.jal   event
    l.jr    r2
# as the bootstrap's 0x830, with an event at each step: 0x10 begins, 0x11 more than 16 counts, 0x20 + n after each round
check:
    l.ori   r2, r9, 0
    l.addi  r5, r0, 0x10
    l.jal   event
    l.mfspr r6, r0, 0x8848
    l.movhi r7, 0x0100
    l.or    r6, r6, r7
    l.mtspr r0, r6, 0x8848
    l.addi  r6, r0, 0x700
    l.mtspr r0, r6, 0x9800
    l.addi  r6, r0, 0x3fff
    l.mtspr r0, r6, 0x9808
    l.mtspr r0, r0, 0x9804
    l.mfspr r6, r0, 0x9800
    l.ori   r6, r6, 1
    l.mtspr r0, r6, 0x9800
    l.ori   r3, r0, 0xffff
2:  l.mfspr r6, r0, 0x9804
    l.sfgtui r6, 16
    l.bf    3f
    l.addi  r3, r3, -1
    l.sfnei r3, 0
    l.bf    2b
    l.addi  r5, r0, 0x1f                # never: the bootstrap would take the other oscillator
    l.jal   event
    l.jr    r2
3:  l.addi  r5, r0, 0x11
    l.jal   event
    l.addi  r3, r0, 20
4:  l.mtspr r0, r0, 0x9804
    l.addi  r6, r0, 28000
5:  l.addi  r6, r6, -1
    l.nop
    l.nop
    l.sfnei r6, 0
    l.bf    5b
    l.movhi r6, 5
    l.ori   r6, r6, 0x3d
    l.mtspr r0, r6, 0x880c
    l.addi  r5, r3, 0x20
    l.jal   event
    l.mfspr r6, r0, 0x9804
    l.sfgtui r6, 600
    l.bf    6f
    l.addi  r3, r3, -1
    l.sfnei r3, 0
    l.bf    4b
6:  l.jr    r2
over:
    l.addi  r5, r0, 0x3dfc
    l.movhi r6, 0x444f
    l.ori   r6, r6, 0x4e45
    l.sw    0(r5), r6
    l.movhi r7, 0x10
    l.ori   r7, r7, 0x4864
    l.jr    r7
event:                                  # r5: what; changes r7, r8, r12 only
    l.addi  r7, r0, 0x3bfc
    l.lwz   r8, 0(r7)
    l.mfspr r12, r0, 0x9804
    l.sw    0(r8), r12
    l.mfspr r12, r0, 0x9814
    l.sw    4(r8), r12
    l.mfspr r12, r0, 0x9824
    l.sw    8(r8), r12
    l.sw    12(r8), r5
    l.addi  r8, r8, 16
    l.sw    0(r7), r8
    l.jr    r9
end:
