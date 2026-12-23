/* Capture side of the Vision Print Camera 211646: the SoC's sensor input block (0xb000..0xb1e8), its clock gate and its interrupt mask.
 *
 * Every function names the stock routine it copies (RAM address in re/stock-211646.dis; flash offset = RAM - 0x01ffde00). The stock routines
 * 0x0202f274..0x0202feb0 are instruction-for-instruction the Action Vision's (re/sensor/notes.md), which is where the reference SDK's
 * camera.c took its register meanings from; where this file follows the SDK and not this camera's stock code, the comment says "SDK:".
 * Nothing here is compiled from the SDK's camera.c (its Action Vision start-up pulses PD0, a motor phase on this board).
 *
 * This file writes no pin register: the registers it may write are 0xb000..0xb1e8, bit 27 of 0x8840 and bit 14 of 0x4800, and
 * check_disasm.py checks that in the built image. The sensor pins, MCLK and I2C are in sensor_stock.c.
 *
 * The stock firmware runs this block from interrupt 14 (handler 0x0202efa8). This image has no interrupt handler: it keeps interrupt 14
 * masked, as the stock "capture off" does, and polls 0xb00c from the main loop (SDK: camera.c apx_camera_poll does the same).
 */
#include <appotech/soc.h>
#include "capture_stock.h"
#define STK_SCALER_FILTER
#include "stock_tables.inc"

/* The DVP set-up below is the stock code's path for a config of type 3 with the optional fields at +8..+20 zero. */
_Static_assert(STK39_TYPE == 3 && STK39_CFG8 == 0 && STK39_CFG12 == 0 && STK39_CFG16 == 0 && STK39_CFG20 == 0, "ID 39 config is not the one this file follows");
_Static_assert(STK39_CFG32 == 2 && STK39_CFG36 == 1 && STK39_CFG40 == 1 && STK39_WIDTH == 640 && STK39_HEIGHT == 480, "ID 39 config is not the one this file follows");

#define SET(reg, bits)   apx_spr_write(reg, apx_spr_read(reg) | (uint32_t)(bits))
#define CLEAR(reg, bits) apx_spr_write(reg, apx_spr_read(reg) & ~(uint32_t)(bits))

static unsigned used;      /* set by the first write: apx_camera_shutdown() does nothing before that */

const uint16_t cap_regs[CAP_REGS] = {0xb000, 0xb004, 0xb008, 0xb00c, 0xb014, 0xb018, 0xb01c, 0xb030, 0xb034, 0xb060, 0xb064, 0xb068, 0xb180, 0xb184, 0xb188,
                                     0x8840, 0x4800};
void cap_snapshot(uint32_t values[CAP_REGS]) { for (unsigned i = 0; i < CAP_REGS; ++i) values[i] = apx_spr_read(cap_regs[i]); }

/* Clock gate of the block: stock 0x0202f40c..0x0202f414 calls 0x02027730(27, 1), which clears bit 27 of 0x8840 (0x0202776c..0x0202777c).
 * It is the first thing the stock DVP set-up does (0x0203a560 -> 0x0202f3fc), before any 0xb0xx access. SDK: update(0x8840, 1<<27, 0). */
void cap_gate_on(void) { used = 1; CLEAR(0x8840, 0x08000000u); }

/* Stock 0x0202feb0 with r3 = 0 (0x0202fefc..0x0202ff28): 0xb014 bit 31 off, 0xb000 bit 0 off, then 0x02027104(14, 0), which clears bit 14
 * of the interrupt mask 0x4800 (0x02027134..0x0202713c). */
void cap_disable(void) {
    CLEAR(0xb014, 0x80000000u);                /* 0x0202ff00..0x0202ff14 */
    CLEAR(0xb000, 1u);                         /* 0x0202ff18..0x0202ff24 */
    CLEAR(0x4800, 0x4000u);                    /* 0x0202ff28 -> 0x0202713c */
}
/* Stock 0x0202feb0 with r3 = 1 (0x0202fed0..0x0202fef0): 0xb014 bit 31 on, 0xb000 bit 0 on. The stock code then unmasks interrupt 14
 * (0x02027104(14, 1)); this image does not, because it has no handler: interrupt 14 stays masked and the status is polled. */
void cap_enable(void) {
    SET(0xb014, 0x80000000u);                  /* 0x0202fed0..0x0202fee0 */
    SET(0xb000, 1u);                           /* 0x0202fee4..0x0202fef0 */
    CLEAR(0x4800, 0x4000u);                    /* NOT stock (it sets the bit): keep interrupt 14 masked. SDK: camera.c update(0x4800, 1<<14, 0) */
}
/* Stock 0x0202f8f4 with r3 = 0 (0x0202f944..0x0202f97c), called by the preview stop 0x02033d6c at 0x02033d84. */
void cap_scaled_off(void) {
    CLEAR(0xb018, 0x00040000u);                /* 0x0202f944..0x0202f95c */
    CLEAR(0xb014, 0x00080042u);                /* 0x0202f958..0x0202f970: AND with 0xfff7ffbd */
    apx_spr_write(0xb00c, 0x0008005au);        /* 0x0202f974..0x0202f97c */
}

/* Stock 0x0203a528 with the ID 39 config (flash 0x7eed4: type 3, 640 x 480, +32 = 2, +36 = 1, +40 = 1, +8..+20 = 0), then 0x0202f370.
 * The pins part of its first call (0x0202f3fc -> 0x0202f3a4) is stk_dvp_pins() in sensor_stock.c; the caller runs it just before this.
 * The result is 0xb000 = 0x286 and 0xb01c = 0x01df027f, the values the SDK writes for this sensor. The SDK also writes 0xb020 and
 * 0xb024; the stock code only does that for the built-in test pattern profile (0x0203a638..0x0203a64c), so this file does not. */
void cap_dvp_setup_id39(void) {
    cap_gate_on();                                            /* 0x0203a560 -> 0x0202f40c..0x0202f414 */
    apx_spr_write(0xb000, 0);                                 /* 0x0203a56c: 0x0202f648(-1, 0): 0xb000 &= ~0xffffffff */
    CLEAR(0xb000, 6u);                                        /* 0x0203a578: 0x0202f534(config +36, config +40): 0x0202f544..54 */
    SET(0xb000, 4u);                                          /*   +36 = 1: 0x0202f564..6c */
    SET(0xb000, 2u);                                          /*   +40 = 1: 0x0202f578..84 */
    apx_spr_write(0xb01c, ((STK39_HEIGHT << 16) + 0xffff0000u) | (STK39_WIDTH - 1u));   /* 0x0203a584: 0x0202f7c8(640, 480): 0x01df027f */
    CLEAR(0xb000, 0x300u);                                    /* 0x0203a598: 0x0202f598(config +32): 0x0202f5a4..b8 */
    SET(0xb000, STK39_CFG32 << 8);                            /*   0x0202f5c0..c8 */
    CLEAR(0xb000, 0xc0u);                                     /* 0x0203a5a0: 0x0202f5dc(3): 0x0202f5e8..fc */
    CLEAR(0xb000, 0xc00u);                                    /*   0x0202f604..10 */
    SET(0xb000, ((STK39_TYPE - 1u) & 3u) << 6);               /*   type > 2: 0x0202f624..34 */
    CLEAR(0xb000, 0x3c000000u);                               /* 0x0203a5dc: 0x0202f684(config +8 = 0): 0x0202f6c4..d8 */
    CLEAR(0xb000, 0x03c00000u);                               /* 0x0203a5e4: 0x0202f6ec(config +12 = 0): 0x0202f718..28 */
    CLEAR(0xb000, 8u);                                        /* 0x0203a5ec: 0x0202f73c(config +16 = 0): 0x0202f764..6c */
                                                              /* 0x0203a5f4: 0x0202f780(config +20 = 0) writes nothing */
    apx_spr_write(0xb014, 0x8002f818u);                       /* 0x020495f4 (and 0x020025ac): 0x0202f370 */
}

/* Stock 0x02033f40 (the preview start, called by the sensor switch at 0x02049614) -> scaler 0x0202f9d4, with the whole 640 x 480 picture as
 * the source window. The stock code takes the output size, the window and the pitch from its display structure, which was not traced; the
 * values here (the screen's 320 x 240, pitch 320, full window) go through the stock formulas. SDK: apx_camera_scaled_start writes the same
 * registers with the same formulas and was validated at 320 x 240 on the sister camera. */
#define FILTER(n) apx_spr_write(0xb18c + 4u * (n), stk_scaler_filter[n])
int cap_scaled_start(uint8_t *luma, uint8_t *chroma, unsigned width, unsigned height, unsigned pitch) {
    apx_spr_write(0xb030, (STK39_WIDTH << 16) | 0u);          /* 0x0202fa4c: (window end x << 16) | window start x */
    apx_spr_write(0xb034, (STK39_HEIGHT << 16) | 0u);         /* 0x0202fa58 */
    SET(0xb004, 0x00020000u);                                 /* 0x0202fa60: 0x0202e1d4(0x20000, 1) */
    apx_spr_write(0xb180, (height << 16) | width);            /* 0x0202fa7c */
    apx_spr_write(0xb184, (STK39_WIDTH << 16) / (width >> 1));    /* 0x0202fa84: (window width << 16) / (output width / 2) */
    apx_spr_write(0xb188, (STK39_HEIGHT << 16) / (height >> 1));  /* 0x0202fa88 */
    /* 0x0202fa9c..0x0202fb58: the 24 filter words, 0xb18c..0xb1e8. The stock code writes them once (flag at 0x02081348); here at every start.
     * SDK: every start as well. */
    FILTER(0); FILTER(1); FILTER(2); FILTER(3); FILTER(4); FILTER(5); FILTER(6); FILTER(7); FILTER(8); FILTER(9); FILTER(10); FILTER(11);
    FILTER(12); FILTER(13); FILTER(14); FILTER(15); FILTER(16); FILTER(17); FILTER(18); FILTER(19); FILTER(20); FILTER(21); FILTER(22); FILTER(23);
    apx_spr_write(0xb068, pitch);                             /* 0x0202fb64 */
    SET(0xb004, 0x00400000u);                                 /* 0x0202fb74: 0x0202e1d4(0x400000, 1) */
    SET(0xb008, 0x00080000u);                                 /* 0x0202fb7c..84: latch the scaler parameters */
    CLEAR(0xb018, 0x00020000u);                               /* 0x02034024: 0x0202fe74(0x20000, 0) */
    SET(0xb018, 0x00200000u);                                 /* 0x02034030: 0x0202fe74(0x200000, 1): "re-arm allowed" (tested at 0x0202f99c) */
    apx_spr_write(0xb060, (uint32_t)(uintptr_t)luma);         /* 0x0203403c: 0x0202f8c8 */
    apx_spr_write(0xb064, (uint32_t)(uintptr_t)chroma);
    /* 0x02034040..0x02034054: wait until 0xb008 bit 19 reads 0 (0x0202fe4c), at most 0x90000 times round. Here: at most about 60 ms. */
    int latched = 0;
    for (uint32_t end = apx_ticks() + 1966u; !apx_deadline_expired(end);) {
        if (!(apx_spr_read(0xb008) & 0x00080000u)) { latched = 1; break; }
        apx_maintenance();
    }
    apx_spr_write(0xb00c, 0x5au);                             /* 0x0203405c: 0x0202f8f4(1): 0x0202f90c..14 */
    SET(0xb014, 0x8008005au);                                 /*   0x0202f918..2c */
    SET(0xb018, 0x00040000u);                                 /*   0x0202f930..3c: arm one scaled frame */
    return latched;
}

uint32_t cap_status(void) { return apx_spr_read(0xb00c); }                       /* 0x0202efcc */
int cap_armed(void) { return (apx_spr_read(0xb018) & 0x00040000u) != 0; }
/* The stock handler acknowledges each event it serves (0x0202f064) and finally everything it read (0x0202f20c..0x0202f210). */
void cap_ack(uint32_t status) { apx_spr_write(0xb00c, status); }
/* What the stock "scaled frame complete" handler 0x02034294 does on the capture side: next destination (0x02034490 or 0x020344c0:
 * 0x0202f8c8), then 0x020344a4: 0x0202f990, which arms the next frame if 0xb018 bit 21 is set. */
void cap_rearm(uint8_t *luma, uint8_t *chroma) {
    apx_spr_write(0xb060, (uint32_t)(uintptr_t)luma);         /* 0x0202f8d8 */
    apx_spr_write(0xb064, (uint32_t)(uintptr_t)chroma);       /* 0x0202f8e4 */
    if (apx_spr_read(0xb018) & 0x00200000u) SET(0xb018, 0x00040000u);   /* 0x0202f99c..0x0202f9c0 */
}
/* The stock handler's reaction to two of the error events, without its call of 0x0202d8f4 (a write to 0x8980, a register outside this
 * block whose purpose is not known). The caller acknowledges the status afterwards. */
void cap_recover(uint32_t status) {
    if (status & 0x10u) {
        CLEAR(0xb000, 0x0c000000u);                           /* 0x0202efe8..0x0202effc */
        SET(0xb000, 0x04000000u);                             /* 0x0202f000..0x0202f00c */
        if (apx_spr_read(0xb018) & 0x00040000u) {             /* 0x0202f110..0x0202f124 */
            CLEAR(0xb018, 0x00040000u);                       /* 0x0202f128..0x0202f138 */
            SET(0xb018, 0x00040000u);                         /* 0x0202f144..0x0202f150 */
        }
    }
    if (status & 0x40u) {
        CLEAR(0xb014, 0x40u);                                 /* 0x0202f164..0x0202f17c */
        CLEAR(0xb018, 0x00040000u);                           /* 0x0202f184..0x0202f190 */
        apx_spr_write(0xb00c, 0x40u);                         /* 0x0202f194..0x0202f198 */
        SET(0xb018, 0x00040000u);                             /* 0x0202f1a0..0x0202f1ac */
        SET(0xb014, 0x40u);                                   /* 0x0202f1b0..0x0202f1b8 */
    }
}

/* The SDK calls this before it powers off or returns to the BootROM loader (runtime.c, power.c; a weak empty function otherwise):
 * the stock "capture off" and "scaled output off", so that no frame is being written into RAM afterwards. */
void apx_camera_shutdown(void);
void apx_camera_shutdown(void) {
    if (!used) return;
    cap_disable();
    cap_scaled_off();
}
