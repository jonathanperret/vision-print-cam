/* Interrupt entry points and the test run of irqtests. No stack is used on either side: what r1 holds on entry is a question here.
 * Written: SPR 0x18 (bits 1, 2, and the flags 9, 10), 0x40, 0x4800, 0x98b0/0x98b4 (timer acknowledge, stock 0x02028fd4, 0x02029018),
 * 0x9820..0x9828 and 0x9830..0x9838 (timers 2 and 3, stock 0x02029144, 0x02029158). Nothing else; no pin. */
#include "irq.h"
    .nodelay
    .text
    .macro ENTRY base, hook
    l.sw \base+12(r0),r3
    l.sw \base+16(r0),r4
    l.ori r3,r0,0x9834
    l.mfspr r3,r3,0
    l.sw \base+0(r0),r3
    .endm
    .macro SAVE base
    l.sw \base+4(r0),r1
    l.sw \base+8(r0),r2
    .irp n,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31
    l.sw \base+4*\n(r0),r\n
    .endr
    l.mfspr r3,r0,0x40
    l.sw \base+4*W_EPCR(r0),r3
    l.mfspr r3,r0,0x30
    l.sw \base+4*W_ESR(r0),r3
    l.ori r3,r0,0x18
    l.mfspr r3,r3,0
    l.sw \base+4*W_SR18(r0),r3
    l.ori r3,r0,0x480c
    l.mfspr r3,r3,0
    l.sw \base+4*W_NUMBER(r0),r3
    .endm
    .macro ADDRESS reg, symbol
    l.movhi \reg,hi(\symbol)
    l.ori \reg,\reg,lo(\symbol)
    .endm

    .global irt_entry50, irt_entry80, irt_common50, irt_fast50, irt_run, irt_after, irt_sled_nop, irt_sled_count, irt_wait_in_handler
irt_entry50:
    ENTRY AREA50
    l.lwz r4,V_HOOK50(r0)
    l.jr r4
irt_common50:
    SAVE AREA50
    l.ori r4,r0,AREA50
    l.ori r5,r0,0x50
    l.j common
irt_entry80:
    l.movhi r0,0                    /* in case this vector starts with registers of its own */
    ENTRY AREA80
    SAVE AREA80
    l.ori r4,r0,AREA80
    l.ori r5,r0,0x80
common:
    l.lwz r6,V_COUNT(r0)
    l.sfgeui r6,RECORDS
    l.bf escape
    l.addi r7,r6,1
    l.sw V_COUNT(r0),r7
    l.slli r7,r6,7                  /* RECORD_WORDS * 4 = 192 = 128 + 64 */
    l.slli r6,r6,6
    l.add r6,r6,r7
    ADDRESS r31,irt_records
    l.add r31,r31,r6
    /* copy the record out of the fixed area before anything can interrupt this handler */
    l.ori r7,r31,0
    l.addi r8,r4,4*(W_NUMBER+1)
1:  l.lwz r6,0(r4)
    l.sw 0(r7),r6
    l.addi r4,r4,4
    l.addi r7,r7,4
    l.sfne r4,r8
    l.bf 1b
    l.sw 4*W_VECTOR(r31),r5
    l.lwz r6,V_DEPTH(r0)
    l.sw 4*W_DEPTH(r31),r6
    l.addi r6,r6,1
    l.sw V_DEPTH(r0),r6
    l.lwz r6,V_CURRENT(r0)
    l.sw 4*W_OUTER(r31),r6
    l.sw V_CURRENT(r0),r31
    /* the line: bits 0..4 of 0x480c for vector 0x50, 16..20 for 0x80, as the stock dispatchers read it */
    l.lwz r6,4*W_NUMBER(r31)
    l.sfeqi r5,0x50
    l.bf 2f
    l.srli r6,r6,16
2:  l.andi r6,r6,31
    l.sw 4*W_LINE(r31),r6
    l.sfeqi r6,2
    l.bf 3f
    l.sfeqi r6,3
    l.bf 4f
    l.mtspr r0,r0,0x4800            /* not one of ours: mask everything and let the report say so */
    l.j 5f
3:  l.mtspr r0,r0,0x9820
    l.ori r7,r0,0x98b0
    l.addi r8,r0,-5
    l.j 6f
4:  l.mtspr r0,r0,0x9830
    l.ori r7,r0,0x98b4
    l.addi r8,r0,-9
6:  l.mfspr r6,r7,0
    l.ori r6,r6,0x20
    l.mtspr r7,r6,0
    l.ori r7,r0,0x4800
    l.mfspr r6,r7,0
    l.and r6,r6,r8
    l.mtspr r0,r6,0x4800
5:  l.ori r7,r0,0x480c
    l.mfspr r6,r7,0
    l.sw 4*W_CLEARED(r31),r6
    l.lwz r6,V_MODE(r0)
    l.andi r6,r6,MODE_WAIT
    l.sfeqi r6,0
    l.bf 7f
    l.ori r7,r0,0x18
    l.mfspr r6,r7,0
    l.lwz r8,V_NEST(r0)
    l.or r6,r6,r8
    l.mtspr r0,r6,0x18
irt_wait_in_handler:
    .rept 2048
    l.nop
    .endr
    l.ori r7,r0,0x18
    l.mfspr r6,r7,0
    l.addi r8,r0,-7
    l.and r6,r6,r8
    l.mtspr r0,r6,0x18
    l.lwz r31,V_CURRENT(r0)
    l.lwz r6,4*W_EPCR(r31)
    l.mtspr r0,r6,0x40
7:  l.ori r7,r0,0x18
    l.mfspr r6,r7,0
    l.sw 4*W_18LATE(r31),r6
    l.lwz r6,4*W_OUTER(r31)
    l.sw V_CURRENT(r0),r6
    l.lwz r6,V_DEPTH(r0)
    l.addi r6,r6,-1
    l.sw V_DEPTH(r0),r6
    /* leave the flags as asked; from here on only instructions that do not touch them (l.lwz, l.ori, l.movhi) */
    l.lwz r6,V_MODE(r0)
    l.andi r7,r6,MODE_SPOIL
    l.sfeqi r7,0
    l.bf restore
    l.andi r7,r6,MODE_LEAVE_FLAGS
    l.sfeqi r7,0
    l.bf 8f
    l.addi r6,r0,-1
    l.add r6,r6,r6
    l.sfeq r0,r0
    l.j 9f
8:  l.add r6,r0,r0
    l.sfne r0,r0
9:  .irp n,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31
    l.movhi r\n,0xdead
    l.ori r\n,r\n,\n
    .endr
    l.rfe
    l.nop
restore:
    l.andi r7,r6,MODE_LEAVE_FLAGS
    l.sfeqi r7,0
    l.bf 8f
    l.addi r6,r0,-1
    l.add r6,r6,r6
    l.sfeq r0,r0
    l.j 9f
8:  l.add r6,r0,r0
    l.sfne r0,r0
9:  .irp n,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31
    l.lwz r\n,4*\n(r31)
    .endr
    l.rfe
    l.nop
/* Too many interrupts in one run: return to the end of the run instead of the interrupted code, everything masked. */
escape:
    l.mtspr r0,r0,0x4800
    l.addi r6,r0,1
    l.sw V_ESCAPED(r0),r6
    ADDRESS r6,irt_after
    l.mtspr r0,r6,0x40
    l.rfe
    l.nop

/* I8: timer 3 runs on; count, sum, least, most and a 16-step histogram of timer 3's count on entry. Only run once I4 has shown that
 * l.rfe gives the flags back. */
irt_fast50:
    l.sw F_SAVE(r0),r5
    l.sw F_SAVE+4(r0),r6
    l.ori r4,r0,0x98b4
    l.mfspr r5,r4,0
    l.ori r5,r5,0x20
    l.mtspr r4,r5,0
    l.andi r3,r3,0xffff
    l.lwz r5,F_N(r0)
    l.addi r5,r5,1
    l.sw F_N(r0),r5
    l.lwz r5,F_SUM(r0)
    l.add r5,r5,r3
    l.sw F_SUM(r0),r5
    l.lwz r5,F_MIN(r0)
    l.sfltu r3,r5
    l.bnf 1f
    l.sw F_MIN(r0),r3
1:  l.lwz r5,F_MAX(r0)
    l.sfgtu r3,r5
    l.bnf 2f
    l.sw F_MAX(r0),r3
2:  l.srli r3,r3,3
    l.sfgtui r3,15
    l.bnf 3f
    l.ori r3,r0,15
3:  l.slli r3,r3,2
    l.lwz r5,F_HIST(r3)
    l.addi r5,r5,1
    l.sw F_HIST(r3),r5
    l.lwz r5,F_SAVE(r0)
    l.lwz r6,F_SAVE+4(r0)
    l.lwz r3,AREA50+12(r0)
    l.lwz r4,AREA50+16(r0)
    l.rfe
    l.nop

/* void irt_run(uint32_t *scratch): one run, described by the V_ words. r1 points into scratch during the wait. */
    .type irt_run,@function
irt_run:
    .irp n,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31
    l.sw MAINREGS+4*\n(r0),r\n
    .endr
    l.ori r4,r0,0x18
    l.mfspr r5,r4,0
    l.addi r6,r0,-1543              /* not 0x606: both enables, compare flag, carry (writing 0x18 sets the flags) */
    l.and r5,r5,r6
    l.sw V_SR18(r0),r5
    l.mtspr r0,r5,0x18
    /* acknowledge anything old, then start the timers in the stock order: control (prescaler 3: 18 MHz), reload, count */
    l.ori r4,r0,0x98b0
    l.mfspr r5,r4,0
    l.ori r5,r5,0x20
    l.mtspr r4,r5,0
    l.ori r4,r0,0x98b4
    l.mfspr r5,r4,0
    l.ori r5,r5,0x20
    l.mtspr r4,r5,0
    l.ori r7,r0,0x1809
    l.lwz r5,V_PERIOD2(r0)
    l.sfeqi r5,0
    l.bf 1f
    l.mtspr r0,r7,0x9820
    l.mtspr r0,r5,0x9828
    l.mtspr r0,r0,0x9824
1:  l.lwz r5,V_PERIOD3(r0)
    l.sfeqi r5,0
    l.bf 2f
    l.mtspr r0,r7,0x9830
    l.mtspr r0,r5,0x9838
    l.mtspr r0,r0,0x9834
2:  l.lwz r5,V_LINES(r0)
    l.mtspr r0,r5,0x4800
    l.lwz r6,V_MODE(r0)
    l.andi r5,r6,MODE_PENDING_FIRST
    l.sfeqi r5,0
    l.bf 4f
    /* 8 ticks of the 32768 Hz counter (244 us): both timers have expired */
    l.ori r4,r0,0x9804
    l.mfspr r5,r4,0
3:  l.mfspr r7,r4,0
    l.sub r7,r7,r5
    l.andi r7,r7,0x3fff
    l.sfltui r7,8
    l.bf 3b
4:  l.ori r4,r0,0x480c
    l.mfspr r5,r4,0
    l.sw V_PENDING(r0),r5
    /* where to wait: r29; what goes into SPR 0x18: r30; r1: the middle of the scratch area. The others get their pattern. */
    ADDRESS r29,irt_sled_nop
    l.andi r5,r6,MODE_COUNT
    l.sfeqi r5,0
    l.bf 5f
    ADDRESS r29,irt_sled_count
5:  l.lwz r30,V_SR18(r0)
    l.lwz r5,V_ENABLE(r0)
    l.or r30,r30,r5
    l.addi r1,r3,1024
    l.lwz r7,V_FLAGS(r0)
    /* the carry first, then the compare flag; nothing below changes either */
    l.andi r5,r7,2
    l.sfeqi r5,0
    l.bf 6f
    l.addi r5,r0,-1
    l.add r5,r5,r5
    l.j 7f
6:  l.add r5,r0,r0
7:  l.andi r7,r7,1
    l.sfeqi r7,1
    .irp n,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,31
    l.movhi r\n,0x5a5a
    l.ori r\n,r\n,\n*0x101
    .endr
    .irp n,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31
    l.sw BEFORE+4*\n(r0),r\n
    .endr
    l.mtspr r0,r30,0x18
    l.jr r29
irt_after:
    .irp n,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31
    l.sw AFTER+4*\n(r0),r\n
    .endr
    l.ori r3,r0,0
    l.bnf 1f
    l.ori r3,r0,1
1:  l.sw V_AFTERF(r0),r3
    l.addc r3,r0,r0
    l.sw V_AFTERC(r0),r3
    l.ori r4,r0,0x18
    l.mfspr r3,r4,0
    l.sw V_AFTER18(r0),r3
    l.lwz r3,V_SR18(r0)
    l.mtspr r0,r3,0x18
    l.mtspr r0,r0,0x9820
    l.mtspr r0,r0,0x9830
    l.mtspr r0,r0,0x4800
    .irp n,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31
    l.lwz r\n,MAINREGS+4*\n(r0)
    .endr
    l.jr r9

/* uint32_t irt_read(uint32_t spr): r10 holds a marker, so that a register file seen through SPRs can be told */
    .global irt_read
    .type irt_read,@function
irt_read:
    l.sw MAINREGS+40(r0),r10
    l.movhi r10,0x1010
    l.ori r10,r10,0xaaaa
    l.mfspr r11,r3,0
    l.lwz r10,MAINREGS+40(r0)
    l.jr r9

/* void irt_flags(uint32_t out[2]): SPR 0x18 with the compare flag and the carry clear, then with both set */
    .global irt_flags
    .type irt_flags,@function
irt_flags:
    l.ori r4,r0,0x18
    l.add r5,r0,r0
    l.sfne r0,r0
    l.mfspr r6,r4,0
    l.addi r5,r0,-1
    l.add r5,r5,r5
    l.sfeq r0,r0
    l.mfspr r7,r4,0
    l.sw 0(r3),r6
    l.sw 4(r3),r7
    l.jr r9

/* void irt_drop_icache(void): instruction cache off, 0x2008 = 0, on again (as the stock firmware, 0x02027384). Off and on alone keeps the old
 * lines: measured on the camera, ../cputests. The builds run on 2026-12-23 did only that. */
    .global irt_drop_icache
    .type irt_drop_icache,@function
irt_drop_icache:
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

    .section .sleds,"ax",@progbits
irt_sled_nop:
    .rept SLED
    l.nop
    .endr
    ADDRESS r29,irt_after       /* so r29 always changes; main.c leaves it out of its comparison */
    l.jr r29
irt_sled_count:
    .rept SLED
    l.addi r10,r10,1
    .endr
    ADDRESS r29,irt_after
    l.jr r29
