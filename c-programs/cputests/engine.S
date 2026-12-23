/* The two ways a job's code is called. Both load r3..r8 from args. The code returns with l.jr r9 and may change r3..r8, r11, r12 and the odd registers from r13. */
#include "engine.h"
    .nodelay
    .text
    .macro LOADARGS
    l.lwz r3,0(r4)
    l.lwz r5,8(r4)
    l.lwz r6,12(r4)
    l.lwz r7,16(r4)
    l.lwz r8,20(r4)
    l.lwz r4,4(r4)
    .endm

/* void eng_time(code, args): timer 3's count just before and just after */
    .global eng_time
    .type eng_time,@function
eng_time:
    l.sw SAVE+36(r0),r9
    l.ori r11,r3,0
    LOADARGS
    l.ori r13,r0,0x9834
    l.mfspr r15,r13,0
    l.sw G_T0(r0),r15
    l.jalr r11
    l.ori r13,r0,0x9834
    l.mfspr r15,r13,0
    l.sw G_T1(r0),r15
    l.lwz r9,SAVE+36(r0)
    l.jr r9

/* void eng_guard(code, args, flags): flags = bits 9 (compare flag) and 10 (carry) of SPR 0x18 at the start */
    .global eng_guard
    .type eng_guard,@function
eng_guard:
    .irp n,1,2,9,10,14,16,18,20,22,24,26,28,30
    l.sw SAVE+4*\n(r0),r\n
    .endr
    l.sw G_VECTOR(r0),r0
    l.sw G_COUNT(r0),r0
    l.ori r11,r3,0
    l.ori r13,r0,0x18
    l.mfspr r15,r13,0
    l.addi r17,r0,-0x607            /* flags 9, 10 and both interrupt enables off */
    l.and r15,r15,r17
    l.or r15,r15,r5
    l.sw G_SR_IN(r0),r15
    LOADARGS
    l.mtspr r13,r15,0
    l.jalr r11
    .irp n,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31
    l.sw SEEN+4*\n(r0),r\n
    .endr
eng_back:
    l.ori r13,r0,0x18
    l.mfspr r15,r13,0
    l.sw G_SR_OUT(r0),r15
    .irp n,1,2,9,10,14,16,18,20,22,24,26,28,30
    l.lwz r\n,SAVE+4*\n(r0)
    .endr
    l.jr r9

/* Exceptions: the slot (main.c) has saved r3 in SEEN and put the vector number in it. No stack. */
    .global eng_exception
eng_exception:
    l.sw G_VECTOR(r0),r3
    l.lwz r3,SEEN+12(r0)
    .irp n,1,2,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31
    l.sw SEEN+4*\n(r0),r\n
    .endr
    l.mfspr r3,r0,0x18
    l.sw G_S18(r0),r3
    l.mfspr r3,r0,0x20
    l.sw G_S20(r0),r3
    l.mfspr r3,r0,0x30
    l.sw G_S30(r0),r3
    l.mfspr r3,r0,0x40
    l.sw G_S40(r0),r3
    l.lwz r4,G_COUNT(r0)
    l.addi r4,r4,1
    l.sw G_COUNT(r0),r4
    l.sfgtui r4,4                   /* going round: jump out whatever the mode */
    l.bf eng_back
    l.lwz r4,G_MODE(r0)
    l.sfeqi r4,1
    l.bf 1f
    l.sfeqi r4,2
    l.bf 2f
    l.j eng_back
1:  l.movhi r3,hi(eng_back)
    l.ori r3,r3,lo(eng_back)
    l.mtspr r0,r3,0x40
    l.rfe
    l.nop
2:  l.lwz r4,G_SKIP(r0)
    l.add r3,r3,r4
    l.mtspr r0,r3,0x40
    l.lwz r3,SEEN+12(r0)
    l.lwz r4,SEEN+16(r0)
    l.rfe
    l.nop

    .global eng_toggle_icache
eng_toggle_icache:                  /* off and on only, as ../irqtests/stubs.S; kept for the start-up comparison in main.c */
    l.ori r6,r0,0x2000
    l.mfspr r7,r6,0
    l.andi r8,r7,0xfffe
    l.mtspr r6,r8,0
    l.nop
    l.nop
    l.mtspr r6,r7,0
    l.nop
    l.jr r9
    l.nop

    .global eng_drop_icache
eng_drop_icache:                    /* off, 0x2008 = 0, on: as the SDK (app_launch.c, spi_overlay.c) */
    l.ori r6,r0,0x2000
    l.mfspr r7,r6,0
    l.andi r8,r7,0xfffe
    l.mtspr r6,r8,0
    l.mtspr r0,r0,0x2008
    l.nop
    l.nop
    l.mtspr r6,r7,0
    l.nop
    l.jr r9
