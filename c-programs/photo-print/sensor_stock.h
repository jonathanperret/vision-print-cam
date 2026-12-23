/* Sensor-side operations of the Vision Print Camera 211646, each one copied from the stock firmware (re/stock-211646.dis).
 * See sensor_stock.c for the stock address behind every register write and NOTES.md for the quoted instructions. */
#ifndef SENSOR_STOCK_H
#define SENSOR_STOCK_H
#include <stdint.h>

/* The four profiles of the stock sensor resource (flash 0x7ec94, 72-byte records, bytes +64..+71), in stock order. */
struct stk_profile { uint8_t id, write_address, read_address, id_register; };
#define STK_PROFILES 4u
extern const struct stk_profile stk_profiles[STK_PROFILES];

/* Result of one bus phase: the raw status word 0x90a4 read after the byte, or a timeout. */
enum { STK_ACK = 0, STK_NACK = 1, STK_TIMEOUT = 2, STK_SKIPPED = 3 };
struct stk_phase { uint8_t result; uint8_t status; };   /* status = low byte of 0x90a4 */
struct stk_id_read {
    struct stk_phase address_w, reg, stop1, address_r, data, stop2;
    uint8_t value;      /* byte read from 0x9098, valid when data.result != STK_TIMEOUT/SKIPPED */
};
struct stk_scan { struct stk_phase address_w, stop; };

/* Every register the probe writes or reads, for the entry/exit report. */
#define STK_REGS 21u
extern const uint16_t stk_regs[STK_REGS];
void stk_snapshot(uint32_t values[STK_REGS]);

/* 0 when the printer head supply PB6 reads low (read only; nothing is written). */
int stk_printer_supply_high(void);

void stk_select(unsigned index);                 /* stock 0x02049048: index 0 at 0x02049110, index 1 at 0x020490a0 */
void stk_bus_setup(struct stk_phase *first_stop);/* stock 0x0204917c..0x0204919c: 50 ms, DVP pins, MCLK 16 MHz, I2C 200 kHz */
void stk_id_read(const struct stk_profile *p, struct stk_id_read *out);   /* stock 0x0204930c..0x0204931c -> 0x02047be0 -> 0x02033538 */
void stk_address_scan(unsigned write_address, struct stk_scan *out);      /* not stock: START, address, STOP */
void stk_restore(const uint32_t entry[STK_REGS]);
void stk_sensor0_power_down(void);               /* PD1 output high: the first step of the stock index-1 selection, 0x020490a0..0x020490c0 */
void stk_i2c_off(void);                          /* stock 0x0202b648 (not called by default) */

/* preview: additions for the live preview image (see sensor_stock.c) */
void stk_dvp_pins(void);                         /* stock 0x0202f3a4 */
void stk_mclk_id39(void);                        /* stock 0x0202f428 with 24 MHz */
unsigned stk_reg_write(unsigned write_address, unsigned reg, unsigned value);   /* stock 0x02033478; STK_ACK, STK_NACK or STK_TIMEOUT */
unsigned stk_program_id39(unsigned *result);     /* stock 0x020493f4..0x020494bc; number of pairs written */
unsigned stk_id39_pairs(void);
unsigned stk_orientation_id39(unsigned index);   /* stock 0x020496f4 */
unsigned stk_effect_none_id39(void);             /* stock 0x02048cd4..0x02048d44 */
#endif
