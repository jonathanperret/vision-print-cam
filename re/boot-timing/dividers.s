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
    l.addi  r1, r0, 0x4f6c
    l.movhi r3, 0x10                    # as 0x1037bc and 0x1014c0
    l.ori   r3, r3, 0x663c
    l.movhi r7, 0x10
    l.ori   r7, r7, 0x494c
    l.jalr  r7
    l.addi  r2, r0, 0x4f74
    l.addi  r6, r0, 0x400
    l.sw    24(r2), r6
    l.sw    20(r2), r0
    l.movhi r6, 0x0313
    l.ori   r6, r6, 0xc00f
    l.sw    28(r2), r6
    l.addi  r6, r0, 0x80
    l.sb    21(r2), r6
    l.addi  r3, r0, 0x3500 + reader - body
    l.movhi r4, 0x10
    l.ori   r4, r4, 0x4a9c
    l.movhi r7, 0x10
    l.ori   r7, r7, 0x0478
    l.jalr  r7                          # start_from(reader, flash_close)
    l.ori   r5, r11, 0x4000             # it came back: no header
    l.jal   event
    l.j     over
# the flash's read routine, timed
reader:
    l.addi  r1, r1, -28
    l.sw    0(r1), r9
    l.sw    4(r1), r3
    l.sw    8(r1), r4
    l.sw    12(r1), r5
    l.sw    16(r1), r6
    l.sfeqi r5, 1
    l.bf    plain
    l.sfeqi r5, 16
    l.bf    slow
    l.addi  r5, r0, 5                   # the application, at 144 MHz
    l.jal   try
    l.addi  r5, r0, 1
    l.jal   try
    l.addi  r5, r0, 0
    l.jal   try
    l.j     over
slow:                                   # the bootstrap, at the slow clock: 9 sectors to 0x2000 three times, then as it should be
    l.addi  r3, r0, 0x2000
    l.sw    4(r1), r3
    l.addi  r5, r0, 9
    l.sw    12(r1), r5
    l.addi  r5, r0, 5
    l.jal   try
    l.addi  r5, r0, 1
    l.jal   try
    l.addi  r5, r0, 0
    l.jal   try
    l.addi  r5, r0, 5
    l.mtspr r0, r5, 0x924c
    l.sw    4(r1), r0
    l.addi  r5, r0, 16
    l.sw    12(r1), r5
plain:
    l.lwz   r3, 4(r1)
    l.lwz   r4, 8(r1)
    l.lwz   r5, 12(r1)
    l.lwz   r6, 16(r1)
    l.jal   read
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 28
    l.jr    r9
try:                                    # r5: the divider
    l.sw    24(r1), r9
    l.mtspr r0, r5, 0x924c
    l.sw    20(r1), r5
    l.ori   r5, r5, 0x1000
    l.jal   event
    l.lwz   r3, 4(r1)
    l.lwz   r4, 8(r1)
    l.lwz   r5, 12(r1)
    l.addi  r6, r0, 0
    l.jal   read
    l.lwz   r5, 20(r1)
    l.ori   r5, r5, 0x2000
    l.jal   event
    l.lwz   r9, 24(r1)
    l.jr    r9
over:
    l.addi  r5, r0, 0x3dfc
    l.movhi r6, 0x444f
    l.ori   r6, r6, 0x4e45
    l.sw    0(r5), r6
    l.movhi r7, 0x10
    l.ori   r7, r7, 0x4864
    l.jr    r7
read:
    l.movhi r7, 0x10
    l.ori   r7, r7, 0x1484
    l.jr    r7
event:                                  # r5: what; changes r7, r8, r12 only
    l.addi  r7, r0, 0x3bfc
    l.lwz   r8, 0(r7)
    l.mfspr r12, r0, 0x9260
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
