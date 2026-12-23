/* Printer-side operations of the first, unpowered printer experiment on the Vision Print Camera 211646.
 * See printer_stock.c for the stock address behind every register write and NOTES.md for the quoted instructions. */
#ifndef PRINTER_STOCK_H
#define PRINTER_STOCK_H
#include <stdint.h>

/* ---- what is read for the report ------------------------------------------------------------------------------------------------ */
#define PST_KINDS 9u            /* per-bank pin registers: 0x8000 + 0x40*k (k = 0..5, 7, 8) and 0x8380, plus 4 * bank */
#define PST_BANKS 4u            /* A, B, D, E: the banks with a printer pin */
#define PST_OTHERS 23u
extern const uint16_t pst_kind_base[PST_KINDS];
extern const char *const pst_kind_name[PST_KINDS];
extern const uint8_t pst_bank_index[PST_BANKS];       /* 0, 1, 3, 4 */
extern const uint16_t pst_other_regs[PST_OTHERS];
struct pst_snapshot { uint32_t pins[PST_KINDS][PST_BANKS]; uint32_t other[PST_OTHERS]; };
void pst_snapshot(struct pst_snapshot *out);          /* reads only */

/* ---- the printer pins (re/printer/stock_model.py, checked against re/stock-211646.dis: see NOTES.md) -------------------------------------- */
struct pst_pin { const char *name; uint8_t bank; uint8_t bit; };      /* bank = index into pst_bank_index */
#define PST_PINS 11u
extern const struct pst_pin pst_pins[PST_PINS];

int pst_supply_high(void);                  /* PB6 level, read only (stock gpio_read 0x020284e4 reads 0x8000 + 4*bank) */
void pst_strobe_low(void);                  /* PA9: level low, output, level low. The only printer output this image drives */
int pst_strobe_reads_high(void);            /* PA9 level bit, read only */

/* Thermistor, stock 0x02049a48: PA6 input with pull-up, one conversion of ADC channel 1. */
void pst_thermistor_pin_setup(void);                         /* stock 0x02049a64: gpio_configure(0, 64, 1, 1) */
void pst_thermistor_pin_restore(const struct pst_snapshot *entry);   /* PA6's bit back to its entry value in the eight registers */
int pst_thermistor_read(uint16_t *value);                    /* 0 = ok; through the SDK's ADC driver, which the key ladder shares */
unsigned pst_temperature_band(unsigned adc);                 /* stock 0x02049a74..0x02049ad8: 8 (<= 404, refused) .. 0 (> 749) */
extern const uint16_t pst_band_limit[8];                     /* 404, 449, 499, 549, 599, 649, 699, 749 */

/* ---- timing ---------------------------------------------------------------------------------------------------------------------- */
void pst_stock_delay20(uint32_t units);     /* stock_loops.S: stock 0x020499c0 */
void pst_stock_delay_ms(uint32_t ms);       /* stock_loops.S: stock 0x020272d8 */
void pst_timer3_start(uint32_t saved[3]);   /* timer 3 free-running at the CPU clock / 128, 16 bits (stock 0x020290c4..0x02029164) */
void pst_timer3_restore(const uint32_t saved[3]);
uint32_t pst_timer3_counts_per_1024_ticks(void);             /* timer 3 against the 32768 Hz reference counter 0x9804: Hz = result * 32 */
uint32_t pst_time_counts(void (*function)(uint32_t), uint32_t argument);   /* timer 3 counts across one call (must stay under 65536) */
uint32_t pst_time_ticks(void (*function)(uint32_t), uint32_t argument);    /* reference ticks across one call (must stay under 0.5 s) */
#endif
