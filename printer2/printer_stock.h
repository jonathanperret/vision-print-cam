/* Printer step 2 on the Vision Print Camera 211646: the head supply on for a few milliseconds, strobe low, no motor.
 * See printer_stock.c for the stock address behind every register write and NOTES.md for the sequence and its deviations from stock. */
#ifndef PRINTER_STOCK_H
#define PRINTER_STOCK_H
#include <stdint.h>

/* ---- hard limits of the supply-on window --------------------------------------------------------------------------------------- */
#define PST_WINDOW_CAP_MS 100u          /* software cap: PB6 goes low once this has passed, whatever else happens */
#define PST_WINDOW_CAP_TICKS (PST_WINDOW_CAP_MS * 32768u / 1000u)       /* reference ticks (32768 Hz, 0x9804) */
#define PST_WINDOW_WATCHDOG 4u          /* watchdog selector during the window, manual mode, no feed inside: ~0.46 s per the SDK's
                                           watchdog.h (measured on another board; not measured on this one) */
#define PST_READS_ON 8u                 /* paper and thermistor readings with the supply on */
#define PST_READS_OFF 8u                /* thermistor readings with the supply off, before and after the window */
_Static_assert(PST_WINDOW_CAP_MS <= 500u, "the supply-on window may not exceed 500 ms");
_Static_assert(PST_READS_ON <= 16u, "bounded number of readings in the window");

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
enum { K_LEVEL, K_DIR, K_PULLUP, K_PULLDOWN, K_8100, K_8140, K_FORCE_HIGH, K_FORCE_LOW, K_8380 };

/* ---- the printer pins (re/printer/stock_model.py, checked against re/mine.dis: see printer1/NOTES.md) ---------------------------- */
struct pst_pin { const char *name; uint8_t bank; uint8_t bit; };      /* bank = index into pst_bank_index */
#define PST_PINS 11u
extern const struct pst_pin pst_pins[PST_PINS];

int pst_supply_high(void);                  /* PB6 level bit, read only */
int pst_strobe_reads_high(void);            /* PA9 level bit, read only */

/* Conditions for raising PB6, read only. Returns 0 if all hold, else a bit set of PST_BAD_* and a text in *why. */
#define PST_BAD_SUPPLY   1u     /* PB6 not an output reading low with no force, pull-up or function bit */
#define PST_BAD_STROBE   2u     /* PA9 not an output reading low with no pull-up, force-high or function bit */
#define PST_BAD_MOTOR    4u     /* a motor phase (PD0, PE10, PA3, PE11) not an output reading low with no force-high */
unsigned pst_check(const char **why);

void pst_strobe_low(void);                  /* PA9: level low, output, level low (stock 0x02049a30, 0x0204ab20, 0x0204ab30) */

/* ---- the window -------------------------------------------------------------------------------------------------------------- */
struct pst_window {
    int ran;                                /* 1 if PB6 was raised */
    int pins_set_up;                        /* 1 if PA6 and PA7 were set up and the thermistor read with the supply off */
    unsigned refused;                       /* PST_BAD_* found just before raising PB6 (then nothing was raised) */
    const char *why;
    uint16_t therm_before[PST_READS_OFF], therm_on[PST_READS_ON], therm_after[PST_READS_OFF];
    int8_t therm_before_err[PST_READS_OFF], therm_on_err[PST_READS_ON], therm_after_err[PST_READS_OFF];
    uint8_t paper_off;                      /* PA7 as an input without pull, supply off, just before PB6 high */
    uint8_t paper_on[PST_READS_ON];         /* PA7 with the supply on (stock 0x02049aec: 1 = no paper) */
    uint8_t paper_after;                    /* PA7 just after PB6 low, still an input */
    unsigned reads_on;                      /* readings actually taken in the window (fewer if the cap was reached) */
    int capped;                             /* 1 if the software cap ended the window */
    uint32_t t_on, t_first_read, t_last_read, t_off;    /* reference ticks (32768 Hz) */
    uint32_t pb6_after_off;                 /* 0x8004 bit 6 read back after the write */
    struct pst_snapshot before, during, after;          /* just before the window (entry values for PA6, PA7), just before PB6 low, after restore */
};
/* The whole experiment of one key press: checks, PA6 and PA7 set up as stock, thermistor with the supply off, PB6 on, waits and reads as
 * stock, PB6 off, thermistor again, PA6 and PA7 put back. Never prints (the UART's pin PA7 is the paper sensor during the window). */
void pst_window(struct pst_window *w);

/* Stock 0x02049a74..0x02049ad8 */
unsigned pst_temperature_band(unsigned adc);
extern const uint16_t pst_band_limit[8];

/* ---- the stock busy loop used for the waits (stock_loops.S) ----------------------------------------------------------------------- */
void pst_stock_delay20(uint32_t units);     /* stock 0x020499c0 */
void pst_stock_delay_ms(uint32_t ms);       /* stock 0x020272d8 (not called; kept so that check_disasm.py compares both loops) */
#endif
