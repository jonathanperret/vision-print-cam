/* Capture side (the SoC's sensor input block, registers 0xb000..0xb1e8) of the Vision Print Camera 211646, register write by register
 * write as its stock firmware does it. See capture_stock.c for the stock address behind every write. */
#ifndef CAPTURE_STOCK_H
#define CAPTURE_STOCK_H
#include <stdint.h>

#define CAP_STATUS_SCALED_DONE 0x00000002u     /* 0xb00c bit 1: the scaled frame is complete (stock event 1, handler 0x02034294) */
#define CAP_STATUS_FRAME_START 0x00000008u     /* 0xb00c bit 3: counted by the stock handler at 0x0202f010 */
#define CAP_STATUS_ERRORS      0x000e0970u     /* mask built at stock 0x0202f0c8 */

void cap_gate_on(void);                        /* stock 0x0202f40c..0x0202f414 */
void cap_disable(void);                        /* stock 0x0202feb0(0) */
void cap_enable(void);                         /* stock 0x0202feb0(1), without unmasking interrupt 14 */
void cap_scaled_off(void);                     /* stock 0x0202f8f4(0) */
void cap_dvp_setup_id39(void);                 /* stock 0x0203a528 for the ID 39 config, then 0x0202f370 */
/* stock 0x02033f40: scaler from the full sensor picture to width x height at this pitch, first destination, arm. Returns 1 when the
 * parameter latch (0xb008 bit 19) cleared within the bounded wait, 0 when it did not (the stock code goes on either way). */
int cap_scaled_start(uint8_t *luma, uint8_t *chroma, unsigned width, unsigned height, unsigned pitch);
uint32_t cap_status(void);                     /* 0xb00c */
int cap_armed(void);                           /* 0xb018 bit 18: set by cap_rearm, cleared by the hardware when the frame is complete */
void cap_ack(uint32_t status);                 /* stock 0x0202f20c..0x0202f210 */
void cap_rearm(uint8_t *luma, uint8_t *chroma);/* stock 0x0202f8c8, then 0x0202f990 */
void cap_recover(uint32_t status);             /* stock 0x0202efd8..0x0202f00c and 0x0202f100..0x0202f1b8 */

#define CAP_REGS 17u
extern const uint16_t cap_regs[CAP_REGS];
void cap_snapshot(uint32_t values[CAP_REGS]);  /* reads only */
#endif
