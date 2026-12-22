/* The boot hook's entry and exits. The vendor bootstrap calls the application through `l.movhi r2 / l.ori r2` at flash 0x528 and
 * a jump through r2; the patched pair points here instead, so on entry r2 holds hook_entry and every other register is as the
 * bootstrap leaves it for the application. All of them are saved, and both exits restore them before jumping, with r2 set to the
 * target as the bootstrap would have set it: the stock application (or an SDK image's apx_spi_entry) sees the state it would see
 * had the bootstrap called it directly. */
    .nodelay
    .section .text.entry,"ax",@progbits
    .global hook_entry
    .type hook_entry,@function
hook_entry:
    /* r2 = hook_entry (the bootstrap's jump register): the save area is addressed from it, so nothing is clobbered first. */
    l.sw  (hook_saved-hook_entry+4*1)(r2),r1
    l.sw  (hook_saved-hook_entry+4*3)(r2),r3
    l.sw  (hook_saved-hook_entry+4*4)(r2),r4
    l.sw  (hook_saved-hook_entry+4*5)(r2),r5
    l.sw  (hook_saved-hook_entry+4*6)(r2),r6
    l.sw  (hook_saved-hook_entry+4*7)(r2),r7
    l.sw  (hook_saved-hook_entry+4*8)(r2),r8
    l.sw  (hook_saved-hook_entry+4*9)(r2),r9
    l.sw  (hook_saved-hook_entry+4*10)(r2),r10
    l.sw  (hook_saved-hook_entry+4*11)(r2),r11
    l.sw  (hook_saved-hook_entry+4*12)(r2),r12
    l.sw  (hook_saved-hook_entry+4*13)(r2),r13
    l.sw  (hook_saved-hook_entry+4*14)(r2),r14
    l.sw  (hook_saved-hook_entry+4*15)(r2),r15
    l.sw  (hook_saved-hook_entry+4*16)(r2),r16
    l.sw  (hook_saved-hook_entry+4*17)(r2),r17
    l.sw  (hook_saved-hook_entry+4*18)(r2),r18
    l.sw  (hook_saved-hook_entry+4*19)(r2),r19
    l.sw  (hook_saved-hook_entry+4*20)(r2),r20
    l.sw  (hook_saved-hook_entry+4*21)(r2),r21
    l.sw  (hook_saved-hook_entry+4*22)(r2),r22
    l.sw  (hook_saved-hook_entry+4*23)(r2),r23
    l.sw  (hook_saved-hook_entry+4*24)(r2),r24
    l.sw  (hook_saved-hook_entry+4*25)(r2),r25
    l.sw  (hook_saved-hook_entry+4*26)(r2),r26
    l.sw  (hook_saved-hook_entry+4*27)(r2),r27
    l.sw  (hook_saved-hook_entry+4*28)(r2),r28
    l.sw  (hook_saved-hook_entry+4*29)(r2),r29
    l.sw  (hook_saved-hook_entry+4*30)(r2),r30
    l.sw  (hook_saved-hook_entry+4*31)(r2),r31
    /* our own stack, then the C side; it returns the address to enter (the stock application) or jumps to the trampoline itself */
    l.movhi r1,hi(hook_stack_top)
    l.ori   r1,r1,lo(hook_stack_top)
    l.jal   hook_main
    l.nop
    /* r11 = where to go. Restore everything but r2, then r2 = target, as the bootstrap's own call would have it. */
    l.movhi r2,hi(hook_saved)
    l.ori   r2,r2,lo(hook_saved)
    l.sw    0(r2),r11                   /* slot 0 (r0's) holds the target */
    l.lwz   r1,4*1(r2)
    l.lwz   r3,4*3(r2)
    l.lwz   r4,4*4(r2)
    l.lwz   r5,4*5(r2)
    l.lwz   r6,4*6(r2)
    l.lwz   r7,4*7(r2)
    l.lwz   r8,4*8(r2)
    l.lwz   r9,4*9(r2)
    l.lwz   r10,4*10(r2)
    l.lwz   r11,4*11(r2)
    l.lwz   r12,4*12(r2)
    l.lwz   r13,4*13(r2)
    l.lwz   r14,4*14(r2)
    l.lwz   r15,4*15(r2)
    l.lwz   r16,4*16(r2)
    l.lwz   r17,4*17(r2)
    l.lwz   r18,4*18(r2)
    l.lwz   r19,4*19(r2)
    l.lwz   r20,4*20(r2)
    l.lwz   r21,4*21(r2)
    l.lwz   r22,4*22(r2)
    l.lwz   r23,4*23(r2)
    l.lwz   r24,4*24(r2)
    l.lwz   r25,4*25(r2)
    l.lwz   r26,4*26(r2)
    l.lwz   r27,4*27(r2)
    l.lwz   r28,4*28(r2)
    l.lwz   r29,4*29(r2)
    l.lwz   r30,4*30(r2)
    l.lwz   r31,4*31(r2)
    l.lwz   r2,0(r2)
    l.jr    r2
    l.nop

    /* 32 words: slot 0 = exit target, slot n = rn at entry (slot 2 unused: r2 is the target). */
    .global hook_saved
    .balign 4
hook_saved:
    .space 4*32

/* The trampoline that finishes an .apx load: copied to TRAMPOLINE (below every claimable window and above the staging area),
 * position-independent (only relative branches), entered with r3 = job table:
 *   word 0 count of jobs, word 1 entry, then per job {destination, source, bytes}; source 0 = clear.
 * Byte loops: the staging and the destinations are word aligned, but simplicity wins over speed here (a few hundred KB). */
    .section .text.tramp,"ax",@progbits
    .global hook_tramp_start,hook_tramp_end
    .balign 4
hook_tramp_start:
    l.lwz   r4,0(r3)                    /* jobs */
    l.lwz   r5,4(r3)                    /* entry */
    l.addi  r3,r3,8
1:  l.sfeqi r4,0
    l.bf    4f
    l.nop
    l.lwz   r6,0(r3)                    /* destination */
    l.lwz   r7,4(r3)                    /* source or 0 */
    l.lwz   r8,8(r3)                    /* bytes */
    l.addi  r3,r3,12
    l.addi  r4,r4,-1
2:  l.sfeqi r8,0
    l.bf    1b
    l.nop
    l.sfeqi r7,0
    l.bf    3f
    l.addi  r13,r0,0
    l.lbz   r13,0(r7)
    l.addi  r7,r7,1
3:  l.sb    0(r6),r13
    l.addi  r6,r6,1
    l.addi  r8,r8,-1
    l.j     2b
    l.nop
4:  /* the registers the bootstrap gave the hook, copied into the job page by the C side (32 words after the jobs) */
    l.ori   r2,r3,0
    l.sw    0(r2),r5
    l.lwz   r1,4*1(r2)
    l.lwz   r3,4*3(r2)
    l.lwz   r4,4*4(r2)
    l.lwz   r5,4*5(r2)
    l.lwz   r6,4*6(r2)
    l.lwz   r7,4*7(r2)
    l.lwz   r8,4*8(r2)
    l.lwz   r9,4*9(r2)
    l.lwz   r10,4*10(r2)
    l.lwz   r11,4*11(r2)
    l.lwz   r12,4*12(r2)
    l.lwz   r13,4*13(r2)
    l.lwz   r14,4*14(r2)
    l.lwz   r15,4*15(r2)
    l.lwz   r16,4*16(r2)
    l.lwz   r17,4*17(r2)
    l.lwz   r18,4*18(r2)
    l.lwz   r19,4*19(r2)
    l.lwz   r20,4*20(r2)
    l.lwz   r21,4*21(r2)
    l.lwz   r22,4*22(r2)
    l.lwz   r23,4*23(r2)
    l.lwz   r24,4*24(r2)
    l.lwz   r25,4*25(r2)
    l.lwz   r26,4*26(r2)
    l.lwz   r27,4*27(r2)
    l.lwz   r28,4*28(r2)
    l.lwz   r29,4*29(r2)
    l.lwz   r30,4*30(r2)
    l.lwz   r31,4*31(r2)
    l.lwz   r2,0(r2)
    l.jr    r2
    l.nop
hook_tramp_end:
