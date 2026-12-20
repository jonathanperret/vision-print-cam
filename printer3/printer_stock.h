/* Printer step 3 on the Vision Print Camera 211646: feed paper a few lines with the stock motor sequence and timing, strobe kept low.
 * See printer_stock.c for the stock address behind every register write and NOTES.md for the sequence and its deviations from stock. */
#ifndef PRINTER_STOCK_H
#define PRINTER_STOCK_H
#include <stdint.h>

/* ---- the feeds ------------------------------------------------------------------------------------------------------------------
 * One line = four half-steps of the stock table (stock feed routine 0x0204a75c; the print loop 0x0204a4e8 also makes four per line).
 * Length per line: 8 lines per mm is an INFERENCE (384 dots on a 48 mm head = 8 dots/mm, and square dots); nothing in the dump says it. */
#define PST_FEED_SHORT_LINES 24u        /* PRINT held 1 s: about 3 mm */
#define PST_FEED_LONG_LINES 160u        /* DOWN held 1 s: about 20 mm (stock feeds 80 lines after every print, 0x0204afb8) */

/* ---- hard limits ------------------------------------------------------------------------------------------------------------------ */
#define PST_LINES_MAX 200u              /* lines per press, whatever is asked */
#define PST_MOTION_CAP_MS 3000u         /* software cap on the motion: no new line is started after this */
#define PST_SUPPLY_CAP_MS 3300u         /* software cap on PB6 high: settle + checks + motion; every wait is bounded by it */
#define PST_MOTION_CAP_TICKS (PST_MOTION_CAP_MS * 32768u / 1000u)       /* reference ticks (32768 Hz, 0x9804) */
#define PST_SUPPLY_CAP_TICKS (PST_SUPPLY_CAP_MS * 32768u / 1000u)
#define PST_WINDOW_WATCHDOG 4u          /* watchdog selector while PB6 is high, manual mode, fed once per line (every ~13 ms): ~0.46 s per
                                           the SDK's watchdog.h (measured on another board; not measured on this one) */
#define PST_READS_OFF 4u                /* thermistor readings with the supply off, before and after */
_Static_assert(PST_FEED_SHORT_LINES <= PST_LINES_MAX && PST_FEED_LONG_LINES <= PST_LINES_MAX, "feeds within the per-press limit");
_Static_assert(PST_LINES_MAX <= 200u, "at most 200 lines (about 25 mm) per press");
_Static_assert(PST_MOTION_CAP_MS <= 3000u, "at most 3 s of motion per press");
_Static_assert(PST_SUPPLY_CAP_MS <= PST_MOTION_CAP_MS + 500u, "supply on at most 0.5 s longer than the motion");
/* Stock timing in delay500 units (0x02049984: 500 passes of the stock loop; 31.25 us nominal, about 41.7 us on the camera, where
 * printer1 measured the same loop at 1.333x its nominal length): */
#define PST_HALF_STEP_UNITS 50u         /* after each half-step: 0x0204a7d0, 0x0204a814, 0x0204a854, 0x0204a894 (and 0x0204a8e4..) */
#define PST_LINE_PAUSE_UNITS 120u       /* after each group of four: 0x0204afc0, 0x0204afd0 */
#define PST_SUPPLY_SETTLE_UNITS 20u     /* after 0x0204a454(1) switches the supply on: 0x0204a4c0 */
/* Expected per line on the camera: (4 x 50 + 120) x 41.7 us = 13.3 ms; 160 lines = 2.13 s (1.6 s nominal), under the 3 s cap. */
_Static_assert(PST_FEED_LONG_LINES * (4u * PST_HALF_STEP_UNITS + PST_LINE_PAUSE_UNITS) * 42u / 1000u < PST_MOTION_CAP_MS,
               "the long feed fits in the motion cap at the measured loop speed");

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

/* ---- the printer pins --------------------------------------------------------------------------------------------------------- */
struct pst_pin { const char *name; uint8_t bank; uint8_t bit; };      /* bank = index into pst_bank_index */
#define PST_PINS 11u
extern const struct pst_pin pst_pins[PST_PINS];

int pst_supply_high(void);                  /* PB6 level bit, read only */
int pst_strobe_reads_high(void);            /* PA9 level bit, read only */
unsigned pst_phases_now(void);              /* motor phase levels, read only: bit 0 PD0, 1 PE10, 2 PA3, 3 PE11 */

/* Conditions for raising PB6 and moving, read only. Returns 0 if all hold, else a bit set of PST_BAD_* and a text in *why. */
#define PST_BAD_SUPPLY   1u     /* PB6 not an output reading low with no force, pull-up or function bit */
#define PST_BAD_STROBE   2u     /* PA9 not an output reading low with no pull-up, force-high or function bit */
#define PST_BAD_MOTOR    4u     /* a motor phase (PD0, PE10, PA3, PE11) not an output reading low with no force-high or function bit */
unsigned pst_check(const char **why);

void pst_strobe_low(void);                  /* PA9: level low, output, level low (stock 0x02049a30, 0x0204ab20, 0x0204ab30) */

/* The stock half-step table (0x0204a75c, decoded in printer_stock.c): bit 0 PD0, 1 PE10, 2 PA3, 3 PE11 */
extern const uint8_t pst_half_step_table[8];

/* ---- one feed ------------------------------------------------------------------------------------------------------------------ */
enum pst_outcome { PST_NOT_RUN, PST_REFUSED_PINS, PST_REFUSED_NO_PAPER, PST_REFUSED_HOT, PST_FED, PST_PAPER_OUT, PST_CAPPED };
extern const char *const pst_outcome_name[];
#define PST_LINE_LOG 200u
struct pst_feed {
    unsigned asked, lines, half_steps;      /* lines asked (clamped to PST_LINES_MAX), lines done, half-steps written */
    enum pst_outcome outcome;
    unsigned refused;                       /* PST_BAD_* found just before raising PB6 */
    const char *why;
    int supply_raised;                      /* 1 if PB6 was raised */
    int pins_set_up;
    uint8_t first_index, next_index;        /* table index of the first half-step, and where the next feed will start */
    uint16_t therm_before[PST_READS_OFF], therm_on, therm_after[PST_READS_OFF];
    int8_t therm_before_err[PST_READS_OFF], therm_on_err, therm_after_err[PST_READS_OFF];
    unsigned therm_band;                    /* stock band of therm_on (0x02049a74..) */
    uint8_t paper_off;                      /* PA7, supply off, just before PB6 high */
    uint8_t paper_on;                       /* PA7 after the stock settle (0x0204af54): 1 = no paper */
    uint8_t paper_line[PST_LINE_LOG];       /* PA7 after each line (not stock: the feed loop does not look) */
    uint8_t paper_end;                      /* PA7 after the motion, before PB6 low */
    uint8_t paper_after;                    /* PA7 just after PB6 low */
    uint32_t t_on, t_motion_start, t_motion_end, t_off;  /* reference ticks (32768 Hz) */
    uint32_t pb6_after_off;                 /* 0x8004 bit 6 read back after the write */
    unsigned phases_after_off;              /* pst_phases_now() after the phases-off write */
    uint32_t watchdog_feeds;
    struct pst_snapshot before, during, after;          /* just before PB6 high (entry values for PA6, PA7), last line, after restore */
};
/* The whole of one key press: checks, PA6 and PA7 set up as stock, PB6 on, the stock waits, paper and thermistor as the stock job, the
 * stock supply routine's phases-off and settle, `lines` lines of the stock feed, phases off, PB6 off, PA6 and PA7 put back. Never prints
 * (the UART's pin PA7 is the paper sensor meanwhile). */
void pst_feed(struct pst_feed *f, unsigned lines);

/* Stock 0x02049a74..0x02049ad8 */
unsigned pst_temperature_band(unsigned adc);
extern const uint16_t pst_band_limit[8];

/* ---- the stock busy loops used for the waits (stock_loops.S) ---------------------------------------------------------------------- */
void pst_stock_delay20(uint32_t units);     /* stock 0x020499c0 */
void pst_stock_delay500(uint32_t units);    /* stock 0x02049984 */
void pst_stock_delay_ms(uint32_t ms);       /* stock 0x020272d8 (not called; kept so that check_disasm.py compares the loops) */
#endif
