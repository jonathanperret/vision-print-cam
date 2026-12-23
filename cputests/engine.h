/* Shared by engine.S, main.c and (by value) run.py. On-chip RAM 0x3800..0x3aff: free in our images, see ../irqtests/irq.h.
 * Jobs, results and work space: 0x02000000..0x0217ffef, RAM that nothing of this image uses. */
#ifndef CPUTESTS_ENGINE_H
#define CPUTESTS_ENGINE_H
#define SAVE 0x3800             /* the C caller's r1..r31, word n = register n */
#define SEEN 0x3880             /* registers after the guarded code, or as the exception found them */
#define G_SR_IN 0x3900
#define G_SR_OUT 0x3904
#define G_VECTOR 0x3908         /* 0 = the code came back by itself */
#define G_S20 0x390c
#define G_S30 0x3910
#define G_S40 0x3914
#define G_S18 0x3918            /* SPR 0x18 on entry to the handler */
#define G_MODE 0x391c           /* handler: 0 jump out, 1 leave with l.rfe, 2 go back to the code with l.rfe at SPR 0x40 + G_SKIP */
#define G_SKIP 0x3920
#define G_COUNT 0x3924          /* exceptions taken */
#define G_T0 0x3930
#define G_T1 0x3934
#define SRAM_CODE 0x3a00        /* jobs may place code or data at 0x3a00..0x3cff */
#endif
