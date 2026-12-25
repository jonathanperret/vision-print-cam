.nodelay
.section .text.probe, "ax"
.global probe_jump, probe_run, probe_return, probe_entry, probe_exit, probe_slot, selftest_fn
probe_run:
l.sw 0x3704(r0), r1
l.sw 0x3708(r0), r2
l.sw 0x370c(r0), r3
l.sw 0x3710(r0), r4
l.sw 0x3714(r0), r5
l.sw 0x3718(r0), r6
l.sw 0x371c(r0), r7
l.sw 0x3720(r0), r8
l.sw 0x3724(r0), r9
l.sw 0x3728(r0), r10
l.sw 0x372c(r0), r11
l.sw 0x3730(r0), r12
l.sw 0x3734(r0), r13
l.sw 0x3738(r0), r14
l.sw 0x373c(r0), r15
l.sw 0x3740(r0), r16
l.sw 0x3744(r0), r17
l.sw 0x3748(r0), r18
l.sw 0x374c(r0), r19
l.sw 0x3750(r0), r20
l.sw 0x3754(r0), r21
l.sw 0x3758(r0), r22
l.sw 0x375c(r0), r23
l.sw 0x3760(r0), r24
l.sw 0x3764(r0), r25
l.sw 0x3768(r0), r26
l.sw 0x376c(r0), r27
l.sw 0x3770(r0), r28
l.sw 0x3774(r0), r29
l.sw 0x3778(r0), r30
l.sw 0x377c(r0), r31
l.lwz r1, 0x3784(r0)
l.lwz r2, 0x3788(r0)
l.lwz r3, 0x378c(r0)
l.lwz r4, 0x3790(r0)
l.lwz r5, 0x3794(r0)
l.lwz r6, 0x3798(r0)
l.lwz r7, 0x379c(r0)
l.lwz r8, 0x37a0(r0)
l.lwz r9, 0x37a4(r0)
l.lwz r10, 0x37a8(r0)
l.lwz r11, 0x37ac(r0)
l.lwz r12, 0x37b0(r0)
l.lwz r13, 0x37b4(r0)
l.lwz r14, 0x37b8(r0)
l.lwz r15, 0x37bc(r0)
l.lwz r16, 0x37c0(r0)
l.lwz r17, 0x37c4(r0)
l.lwz r18, 0x37c8(r0)
l.lwz r19, 0x37cc(r0)
l.lwz r20, 0x37d0(r0)
l.lwz r21, 0x37d4(r0)
l.lwz r22, 0x37d8(r0)
l.lwz r23, 0x37dc(r0)
l.lwz r24, 0x37e0(r0)
l.lwz r25, 0x37e4(r0)
l.lwz r26, 0x37e8(r0)
l.lwz r27, 0x37ec(r0)
l.lwz r28, 0x37f0(r0)
l.lwz r29, 0x37f4(r0)
l.lwz r30, 0x37f8(r0)
l.lwz r31, 0x3800(r0)
l.mtspr r0, r31, 0x18
l.ori r31, r0, 0x1809
l.mtspr r0, r31, 0x9830
l.lwz r31, 0x37fc(r0)
probe_jump:
l.j probe_jump
probe_return:
l.mtspr r0, r0, 0x4800
l.sw 0x360c(r0), r3
l.ori r3, r0, 0
probe_entry:
l.sw 0x3604(r0), r1
l.sw 0x3608(r0), r2
l.sw 0x3610(r0), r4
l.sw 0x3614(r0), r5
l.sw 0x3618(r0), r6
l.sw 0x361c(r0), r7
l.sw 0x3620(r0), r8
l.sw 0x3624(r0), r9
l.sw 0x3628(r0), r10
l.sw 0x362c(r0), r11
l.sw 0x3630(r0), r12
l.sw 0x3634(r0), r13
l.sw 0x3638(r0), r14
l.sw 0x363c(r0), r15
l.sw 0x3640(r0), r16
l.sw 0x3644(r0), r17
l.sw 0x3648(r0), r18
l.sw 0x364c(r0), r19
l.sw 0x3650(r0), r20
l.sw 0x3654(r0), r21
l.sw 0x3658(r0), r22
l.sw 0x365c(r0), r23
l.sw 0x3660(r0), r24
l.sw 0x3664(r0), r25
l.sw 0x3668(r0), r26
l.sw 0x366c(r0), r27
l.sw 0x3670(r0), r28
l.sw 0x3674(r0), r29
l.sw 0x3678(r0), r30
l.sw 0x367c(r0), r31
l.sw 0x3688(r0), r3
l.mfspr r4, r0, 0x40
l.sw 0x3680(r0), r4
l.mfspr r4, r0, 0x18
l.sw 0x3684(r0), r4
l.ori r5, r0, 0x9834
l.mfspr r4, r5, 0
l.sw 0x368c(r0), r4
l.mfspr r4, r0, 0x20
l.sw 0x3690(r0), r4
l.mfspr r4, r0, 0x30
l.sw 0x3694(r0), r4
l.ori r5, r0, 0x480c
l.mfspr r4, r5, 0
l.sw 0x3698(r0), r4
l.mtspr r0, r0, 0x9830
l.ori r5, r0, 0x98b4
l.mfspr r4, r5, 0
l.ori r4, r4, 0x20
l.mtspr r5, r4, 0
l.mtspr r0, r0, 0x4800
l.sfeqi r3, 0
l.bf probe_exit
l.movhi r4, hi(probe_exit)
l.ori r4, r4, lo(probe_exit)
l.mtspr r0, r4, 0x40
l.rfe
probe_exit:
l.lwz r4, 0x3804(r0)
l.mtspr r0, r4, 0x18
l.lwz r1, 0x3704(r0)
l.lwz r2, 0x3708(r0)
l.lwz r3, 0x370c(r0)
l.lwz r4, 0x3710(r0)
l.lwz r5, 0x3714(r0)
l.lwz r6, 0x3718(r0)
l.lwz r7, 0x371c(r0)
l.lwz r8, 0x3720(r0)
l.lwz r9, 0x3724(r0)
l.lwz r10, 0x3728(r0)
l.lwz r11, 0x372c(r0)
l.lwz r12, 0x3730(r0)
l.lwz r13, 0x3734(r0)
l.lwz r14, 0x3738(r0)
l.lwz r15, 0x373c(r0)
l.lwz r16, 0x3740(r0)
l.lwz r17, 0x3744(r0)
l.lwz r18, 0x3748(r0)
l.lwz r19, 0x374c(r0)
l.lwz r20, 0x3750(r0)
l.lwz r21, 0x3754(r0)
l.lwz r22, 0x3758(r0)
l.lwz r23, 0x375c(r0)
l.lwz r24, 0x3760(r0)
l.lwz r25, 0x3764(r0)
l.lwz r26, 0x3768(r0)
l.lwz r27, 0x376c(r0)
l.lwz r28, 0x3770(r0)
l.lwz r29, 0x3774(r0)
l.lwz r30, 0x3778(r0)
l.lwz r31, 0x377c(r0)
l.jr r9
probe_slot:
l.sw 0x360c(r0), r3
selftest_fn:
l.addi r3, r3, 1
l.addi r4, r4, 2
l.addi r5, r5, 3
l.addi r6, r6, 4
l.addi r7, r7, 5
l.addi r8, r8, 6
l.jr r9
