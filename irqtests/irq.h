/* Shared by stubs.S and main.c: the fixed on-chip RAM the interrupt stubs save into. OpenRISC has no scratch register on interrupt
 * entry, so the stubs store relative to r0. 0x3600..0x3cff: not used by the SDK (0x2800 trace ring, 0x2f00 marks, 0x3000..0x34ff
 * post-mortem records) nor by the BootROM loader's stack (0x4f6c, downwards). */
#ifndef IRQTESTS_IRQ_H
#define IRQTESTS_IRQ_H
#define AREA50 0x3600           /* one record, as filled on entry through vector 0x50 */
#define AREA80 0x3700           /* the same for 0x80 */
#define MAINREGS 0x3800         /* the C caller's registers, while irt_run owns all of them */
#define BEFORE 0x3880           /* the values irt_run loads: word n = register n */
#define AFTER 0x3900            /* what it finds in them after the wait: word n = register n */
#define VARS 0x3a00
#define V_HOOK50 (VARS + 0)     /* where vector 0x50 continues: irt_common50, or irt_fast50 for I8 */
#define V_COUNT (VARS + 4)      /* interrupts taken in this run */
#define V_DEPTH (VARS + 8)
#define V_CURRENT (VARS + 12)   /* record of the handler that is running */
#define V_MODE (VARS + 16)
#define V_NEST (VARS + 20)      /* SPR 0x18 bits a handler sets again (MODE_WAIT) */
#define V_ESCAPED (VARS + 24)
#define V_ENABLE (VARS + 28)    /* SPR 0x18 bits set for the wait: enables, compare flag (9), carry (10) */
#define V_FLAGS (VARS + 32)     /* bit 0: compare flag, bit 1: carry, as set before the wait */
#define V_PERIOD2 (VARS + 36)   /* reload value of timer 2; 0 = not used */
#define V_PERIOD3 (VARS + 40)
#define V_SR18 (VARS + 44)      /* SPR 0x18 as found by irt_run */
#define V_AFTER18 (VARS + 48)
#define V_AFTERF (VARS + 52)
#define V_AFTERC (VARS + 56)
#define V_LINES (VARS + 60)     /* interrupt lines enabled for the run */
#define V_PENDING (VARS + 64)   /* SPR 0x480c just before interrupts are allowed */
#define F_N (VARS + 96)         /* irt_fast50: number, sum, least, most, then 16 counters */
#define F_SUM (VARS + 100)
#define F_MIN (VARS + 104)
#define F_MAX (VARS + 108)
#define F_SAVE (VARS + 112)
#define F_HIST (VARS + 128)
#define MODE_WAIT 1             /* the handler sets the V_NEST bits, waits, and writes the return address back before returning */
#define MODE_SPOIL 2            /* the handler returns with every register changed */
#define MODE_LEAVE_FLAGS 4      /* the handler returns with compare flag and carry set (else both clear) */
#define MODE_COUNT 8            /* irt_run waits in the counting run of instructions */
#define MODE_PENDING_FIRST 16   /* irt_run lets the timers expire before it allows interrupts */
#define RECORDS 8
#define RECORD_WORDS 48
/* words of a record after 0 = timer 3's count and 1..31 = r1..r31 */
#define W_EPCR 32                /* SPR 0x40: the return address on this chip (camera, 2026-12-23; the manual's EPCR0, 0x20, read 0) */
#define W_ESR 33                /* SPR 0x30, unknown */
#define W_SR18 34
#define W_NUMBER 35             /* SPR 0x480c on entry */
#define W_VECTOR 36
#define W_DEPTH 37
#define W_OUTER 38
#define W_CLEARED 39            /* SPR 0x480c after the interrupt was acknowledged */
#define W_LINE 40
#define W_18LATE 41             /* SPR 0x18 at the end of the handler */
#define SLED 12288              /* instructions in the wait: 85 us at 144 MHz if each takes one cycle, never less */
#endif
