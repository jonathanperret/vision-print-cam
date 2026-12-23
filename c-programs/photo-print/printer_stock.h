/* photo-print on the Vision Print Camera 211646: a photo through a copy of the stock gray print path (job 0x0204ae8c, print loop 0x0204ab68,
 * strobe 0x02049a00, motor 0x0204a4e8), then the stock 80-line feed; and printer3's paper feed. printer4's file, with the buffer passed in
 * (the photo, photo.c) instead of a built-in pattern, and the time caps raised for 512 lines.
 * See printer_stock.c for the stock address behind every register write and NOTES.md for the sequence and its deviations from stock. */
#ifndef PRINTER_STOCK_H
#define PRINTER_STOCK_H
#include <stdint.h>

/* ---- the print ---------------------------------------------------------------------------------------------------------------------
 * Buffer layout of the stock print loop 0x0204ab68: PST_DOTS rows of `lines` bytes, row k = head dot k, column = printed line,
 * 0 = black, 255 = white. For a photo: row k = picture row k (top row = dot 0), column t = picture column t (left column printed first);
 * photo.c makes it, NOTES.md says why that is upright on the paper. */
#define PST_DOTS 384u                   /* stock: 384 bits shifted per pass (0x0204ad38..0x0204adc0, row count 384) */
#define PST_PASSES 32u                  /* stock: 32 passes per half-line (0x0204ae10), two half-lines per line (0x0204ae28) */
#define PST_PRINT_LINES_MAX 512u        /* the photo: stock size for a 4:3 picture (0x02049cfc..0x02049d30: width (3 * 128 * w / h) & ~31 = 512 for
                                         * 640 x 480, height 384); about 64 mm at the assumed 8 lines per mm */
#define PST_POST_FEED_LINES 80u         /* stock: 40 x two calls of the four-half-step routine after a print (0x0204afb8..0x0204afe0) */
#define PST_FEED_LONG_LINES 160u        /* DOWN held 1 s: printer3's long feed */

/* Strobe count, stock 0x0204abd0..0x0204acc4 and 0x0204adc4..0x0204ae0c: count = (dots >> 3) + 3 * (t + b + 8 + 9 * density), at most
 * 8000, in delay20 units (20 passes of the stock loop: 1.25 us nominal, 1.667 us on the camera, printer1). t from the band (0: 24; 1, 2: 20;
 * 3: 16; 4: 8; 5: 4; 6, 7: -8), b from the battery level byte (> 3: 0; 3: 9; 2: 12; 1: 15; 0: 24), density = settings byte +124.
 * Here: battery level 4 (the value the stock boot writes, 0x02000308..0x0200030c; this image has no battery reading) and density 0 (the
 * least heat if the setting is never negative; the stock default is not known: settings item 37, read through 0x02005850). */
#define PST_BATTERY_TERM 0u             /* b for battery level 4 */
#define PST_DENSITY 0u
#define PST_COUNT_LIMIT 8000u           /* stock 0x0204adfc */
/* HARD CAP per pulse: the stock maximum at band 0 (the coolest band, the longest strobes; the camera reads 811-815 = band 0), battery
 * level > 3, density 0, with at most 192 dots in a pass (a half-line heats only odd or only even dots): (192 >> 3) + 3 * (24 + 0 + 8 + 0). */
#define PST_STROBE_UNITS_MAX 120u
_Static_assert(PST_STROBE_UNITS_MAX == (PST_DOTS / 2u >> 3) + 3u * (24u + PST_BATTERY_TERM + 8u + 9u * PST_DENSITY), "the cap is the stock band-0 maximum");
_Static_assert(PST_STROBE_UNITS_MAX * 5u / 3u <= 200u, "one pulse at most 200 us at the measured 1.667 us per unit (150 us nominal)");
#define PST_LINE_UNITS_MAX (2u * PST_PASSES * PST_STROBE_UNITS_MAX)    /* 7680 units = 12.8 ms of strobe per line on the camera */
_Static_assert(PST_LINE_UNITS_MAX * 5u / 3u <= 12800u, "at most 12.8 ms of strobe per line");
/* Not stock (stock prints whatever it is given): refuse a buffer whose heated dot-passes exceed this share of all dot-passes. After the
 * stock contrast stretch (photo.c, 20..235) a picture heats between 2/32 and 29/32 of its dot-passes; a scene stretched over its own
 * range lands near half (both emulator pictures: see NOTES.md). Over 75 % the picture is mostly black (a covered lens, a dark room): the
 * heaviest load the head can be given, for a picture with nothing in it. */
#define PST_HEAT_PERCENT_MAX 75u

/* Thermistor (PA6, ADC 1; lower = hotter). Stock refuses at band 8 (ADC <= 404) at the job's start (0x0204af68) and again at the print
 * loop's start (0x0204abd0), whose band sets the strobe count for the whole print. Our additions: refuse or stop when a reading fails, is
 * >= PST_THERM_OPEN (open circuit?) or <= PST_THERM_SHORT (short?), and stop the print when a reading taken after a line is band 8.
 * printer4 also stopped when a reading fell more than 60 counts below the print's start; the stock has no such rule (no heat history, no
 * wait between prints: a warmer head only gets a higher band, so shorter pulses), and a full photo from cold already falls about 55
 * counts (806 -> 752 on the camera, 2026-12-21), so a second photo would have been cut short. Dropped (owner, 2026-12-21). */
#define PST_THERM_OPEN 1000u
#define PST_THERM_SHORT 50u

/* ---- hard limits on time ----------------------------------------------------------------------------------------------------------
 * printer4 measured on the camera 20.0 ms per printed line (48 lines, its thermistor read after every line included) and printer3 13.34 ms
 * per fed line. A line's time is the shifting and motor (fixed) plus its 64 strobes, at most 64 x 200 us = 12.8 ms (printer4's densest line
 * took 12.56 ms of strobe in its 20.0 ms), so no line can take much more than 20.3 ms: 512 lines about 10.4 s. The print cap leaves a third
 * more (14 s), the feed cap is printer4's (80 lines take 1.07 s, the 160-line feed 2.13 s), and PB6 is on at most their sum plus 1 s for the
 * stock waits and the thermistor reads before the print: 18 s. Stock has no such cap; it keeps PB6 on for as long as its 672 lines take. */
#define PST_LINES_MAX 200u              /* lines fed per press, whatever is asked */
#define PST_PRINT_CAP_MS 14000u         /* no half-line of the print starts after this */
#define PST_MOTION_CAP_MS 3000u         /* no line of a feed starts after this (feed only, measured from its start) */
#define PST_SUPPLY_CAP_MS 18000u        /* PB6 high at most: every wait and loop is bounded by it */
#define PST_LINE_TENTHS_MS_MAX 203u     /* the longest line expected on the camera, 20.3 ms: printer4's 20.0 ms with every strobe at the cap */
_Static_assert(PST_PRINT_LINES_MAX * PST_LINE_TENTHS_MS_MAX / 10u * 4u / 3u <= PST_PRINT_CAP_MS, "the print cap is a third over 512 lines at 20.3 ms");
#define PST_MS_TICKS(ms) ((ms) * 32768u / 1000u)            /* reference ticks (32768 Hz, 0x9804) */
#define PST_WINDOW_WATCHDOG 4u          /* watchdog selector while PB6 is high, manual mode: ~0.46 s per the SDK's watchdog.h (another board) */
#define PST_READS_OFF 4u                /* thermistor readings with the supply off, before and after */
_Static_assert(PST_FEED_LONG_LINES <= PST_LINES_MAX && PST_POST_FEED_LINES <= PST_LINES_MAX, "feeds within the per-press limit");
_Static_assert(PST_SUPPLY_CAP_MS >= PST_PRINT_CAP_MS + PST_MOTION_CAP_MS + 1000u, "the supply cap leaves room for a full print and feed");
_Static_assert(PST_SUPPLY_CAP_MS <= 18000u, "PB6 on at most 18 s per press");
/* Stock timing in delay500 units (0x02049984: 500 passes of the stock loop; 31.25 us nominal, about 41.7 us on the camera) */
#define PST_HALF_STEP_UNITS 50u         /* feed: after each half-step (0x0204a7d0 ..) */
#define PST_LINE_PAUSE_UNITS 120u       /* feed: after each group of four (0x0204afc0, 0x0204afd0) */
#define PST_SUPPLY_SETTLE_UNITS 20u     /* after 0x0204a454(1) switches the supply on (0x0204a4c0) */
#define PST_PRINT_STEP_UNITS 20u        /* print: after each half-step of 0x0204a4e8 (0x0204a58c, 0x0204a5e4, 0x0204a6dc) */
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
uint32_t pst_other(const struct pst_snapshot *s, uint16_t reg);

/* ---- the printer pins --------------------------------------------------------------------------------------------------------- */
struct pst_pin { const char *name; uint8_t bank; uint8_t bit; };      /* bank = index into pst_bank_index */
#define PST_PINS 11u
extern const struct pst_pin pst_pins[PST_PINS];

int pst_supply_high(void);                  /* PB6 level bit, read only */
int pst_strobe_reads_high(void);            /* PA9 level bit, read only */
unsigned pst_phases_now(void);              /* motor phase levels, read only: bit 0 PD0, 1 PE10, 2 PA3, 3 PE11 */

/* Conditions for raising PB6, read only. Returns 0 if all hold, else a bit set of PST_BAD_* and a text in *why. */
#define PST_BAD_SUPPLY   1u     /* PB6 not an output reading low with no force, pull-up or function bit */
#define PST_BAD_STROBE   2u     /* PA9 not an output reading low with no pull-up, force-high or function bit */
#define PST_BAD_MOTOR    4u     /* a motor phase (PD0, PE10, PA3, PE11) not an output reading low with no force-high or function bit */
#define PST_BAD_LATCH    8u     /* PB5 not an output reading high (as the stock boot leaves it, 0x0204aaf0..0x0204ab0c) with no force or function */
unsigned pst_check(const char **why);

void pst_strobe_low(void);                  /* PA9: level low, output, level low (stock 0x02049a30, 0x0204ab20, 0x0204ab30) */
void pst_cold_setup(void);                  /* after pst_strobe_low: the other printer pins as the stock boot sets them, if it has not run */

/* The stock half-step table (0x0204a75c and 0x0204a4e8, decoded in printer_stock.c): bit 0 PD0, 1 PE10, 2 PA3, 3 PE11 */
extern const uint8_t pst_half_step_table[8];

/* A print buffer's figures (reads only): dark pixels (<= 128), heated dot-passes and their share, and whether it is under the limit */
struct pst_buffer_info { unsigned lines, dark, heated, heated_percent, ok; };
void pst_buffer_figures(const uint8_t *buffer, unsigned lines, struct pst_buffer_info *out);

/* ---- one press ----------------------------------------------------------------------------------------------------------------- */
enum pst_outcome { PST_NOT_RUN, PST_REFUSED_PINS, PST_REFUSED_BUFFER, PST_REFUSED_NO_PAPER, PST_REFUSED_HOT, PST_REFUSED_THERM,
                   PST_DONE, PST_PAPER_OUT, PST_CAPPED, PST_STOPPED_HOT, PST_STOPPED_THERM, PST_STOPPED_BUDGET, PST_STOPPED_STROBE };
extern const char *const pst_outcome_name[];
#define PST_LINE_LOG 200u
#define PST_THERM_TRACE 17u             /* thermistor after lines 0, 32, 64, ... 512 (the last one read), for the report */
struct pst_job {
    unsigned print;                         /* 1: print the buffer then the stock feed; 0: feed only */
    unsigned lines_asked;                   /* lines of the buffer (its width) */
    struct pst_buffer_info buffer_info;
    unsigned asked_feed, lines_printed, lines_fed, half_steps_print, half_steps_feed;
    enum pst_outcome outcome;
    unsigned refused;                       /* PST_BAD_* found just before raising PB6 */
    const char *why;
    int supply_raised, pins_set_up, head_pins_set_up;
    uint8_t print_flag_first, feed_index_first, feed_index_next;
    /* strobes */
    unsigned strobes, strobes_refused;      /* pulses made; calls of the strobe helper that did not raise PA9 (PB6 or PA9 found wrong) */
    uint32_t strobe_units, strobe_units_max, line_units_max, dot_strobes;   /* totals in delay20 units; dot-strobes = sum of dots per pulse */
    unsigned base_count;                    /* 3 * (t + b + 8 + 9 * density) for the band used */
    /* thermistor */
    uint16_t therm_before[PST_READS_OFF], therm_on, therm_print, therm_after[PST_READS_OFF];
    int8_t therm_before_err[PST_READS_OFF], therm_on_err, therm_print_err, therm_after_err[PST_READS_OFF];
    unsigned band_on, band_print;           /* stock bands of therm_on (job, 0x0204af68) and therm_print (print loop, 0x0204abd0) */
    uint16_t therm_line_min, therm_line_max, therm_line_last;   /* readings after each printed line (our addition) */
    unsigned therm_line_reads;
    uint16_t therm_trace[PST_THERM_TRACE];  /* after line 32 n (and the last line read) */
    /* paper */
    uint8_t paper_off, paper_on, paper_end, paper_after;
    unsigned paper_halflines_checked;       /* paper reads after half-lines (stock 0x0204ae1c), all 0 unless the print stopped on one */
    uint8_t paper_line[PST_LINE_LOG];       /* feed: PA7 after each line (not stock) */
    /* times, reference ticks (32768 Hz) */
    uint32_t t_on, t_print_start, t_print_end, t_feed_start, t_feed_end, t_off;
    uint32_t pb6_after_off;                 /* 0x8004 bit 6 read back after the write */
    unsigned phases_after_off, pa9_after;   /* after the phases-off write; PA9 level after the job */
    uint32_t watchdog_feeds;
    struct pst_snapshot before, during, after;   /* just before PB6 high (entry values), end of the motion (PB6 still on), after restore */
};
/* The whole of one key press. buffer != NULL: checks, I2C off and PD13/PD15 as stock, PA6 and PA7 as stock, PB6 on, the stock waits, paper
 * and thermistor as the stock job, the stock supply routine, `lines` (<= PST_PRINT_LINES_MAX) lines of the buffer through the stock print
 * loop, `feed_lines` lines of the stock feed, phases off, PB6 off, everything put back. buffer == NULL: the same without the print and
 * without touching I2C/PD13/PD15, `feed_lines` lines (printer3's feed). The caller stops the image capture before (stock 0x0200980c). */
void pst_job(struct pst_job *j, const uint8_t *buffer, unsigned lines, unsigned feed_lines);

/* Stock 0x02049a74..0x02049ad8 */
unsigned pst_temperature_band(unsigned adc);
extern const uint16_t pst_band_limit[8];
unsigned pst_base_count(unsigned band);     /* 3 * (t + b + 8 + 9 * density); band 8 -> 0 (never used: refused) */

/* ---- the stock busy loops used for the waits (stock_loops.S) ---------------------------------------------------------------------- */
void pst_stock_delay20(uint32_t units);     /* stock 0x020499c0 */
void pst_stock_delay500(uint32_t units);    /* stock 0x02049984 */
void pst_stock_delay_ms(uint32_t ms);       /* stock 0x020272d8 (not called; kept so that check_disasm.py compares the loops) */
#endif
