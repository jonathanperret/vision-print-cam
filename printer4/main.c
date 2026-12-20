/* printer4: printer step 4 on the Vision Print Camera 211646, the first print. RAM image, loaded like the DOOM build.
 *
 *   1. record the printer pins' registers as this image finds them, and after the SDK's start-up (as printer1-3);
 *   2. stop for good if the head supply PB6 reads high: then PA9 is driven low and nothing else on the printer side is ever written;
 *   3. drive the strobe PA9 low (as printer1) and check the conditions (pst_check: PB6, PA9, the four motor phases low outputs, PB5 a high
 *      output);
 *   4. PRINT held 1 s: print the 48-line test pattern through the stock print path, then the stock 80-line feed (printer_stock.c, pst_job);
 *      DOWN held 1 s: feed PST_FEED_LONG_LINES lines (printer4's feed). 5 s between presses;
 *   5. report on the screen, the USB log (tools/apxd.py logs) and the UART. UP, BACK, M or SHUTTER prints the other log page; POWER held
 *      3 s powers off.
 *
 * All register writes of the experiment are in printer_stock.c; this file has none (check_disasm.py checks that).
 */
#include <stdarg.h>
#include <stdio.h>
#include <string.h>

#include <appotech/soc.h>
#include <appotech/usb.h>
#include <appotech/debug.h>
#include <appotech/buttons.h>
#include <appotech/clock.h>
#include <appotech/display.h>
#include <appotech/power.h>
#include <appotech/uart.h>
#include <appotech/watchdog.h>

#include "printer_stock.h"

#define POWER_OFF_MS 3000u
#define HOLD_MS 1000u
#define REPEAT_MS 5000u
#define MAX_RUNS 16u

/* ------------------------------------------------------------------ polling, time */
static void poll(void) {
    apx_debug_poll();
    apx_buttons_poll();
    apx_display_poll();
    apx_maintenance();
}
static uint32_t ms_now(void) { const uint32_t t = apx_ticks(); return (t >> 12) * 125u + (((t & 4095u) * 125u) >> 12); }
static void wait_ms(uint32_t ms) { for (uint32_t end = ms_now() + ms; (int32_t)(ms_now() - end) < 0;) poll(); }
static void flush_uart(void) {
    for (unsigned i = 0; i < 200000; i++) {
        struct apx_uart_info u;
        apx_uart_get_info(&u);
        if (!u.tx_queued) break;
        apx_uart_poll();
        apx_maintenance();
    }
}
static uint32_t ticks_us(uint32_t ticks) { return (uint32_t)(((uint64_t)ticks * 1000000u + 16384u) / 32768u); }

/* ------------------------------------------------------------------ report: two pages kept in RAM (the SDK's log ring holds 4096 bytes) */
#define PAGES 2u
static char page[PAGES][6000];
static unsigned page_length[PAGES];
static void say(unsigned p, const char *format, ...) __attribute__((format(printf, 2, 3)));
static void say(unsigned p, const char *format, ...) {
    char line[240];
    va_list args; va_start(args, format);
    int n = vsnprintf(line, sizeof line, format, args);
    va_end(args);
    if (n < 0) return;
    if ((unsigned)n >= sizeof line) n = sizeof line - 1;
    if (page_length[p] + (unsigned)n + 1 < sizeof page[p]) { memcpy(page[p] + page_length[p], line, (unsigned)n); page_length[p] += (unsigned)n; page[p][page_length[p]++] = '\n'; }
}
static void print_page(unsigned p) {
    for (unsigned i = 0; i < page_length[p];) {
        unsigned n = 0;
        while (i + n < page_length[p] && page[p][i + n] != '\n') ++n;
        printf("%.*s\n", (int)n, page[p] + i);
        flush_uart();
        poll();
        i += n + 1;
    }
}

/* ------------------------------------------------------------------ text screen: 26 x 15 characters, NV21 planes as the DOOM port */
#define W 320u
#define H 240u
#define COLS 26u
#define ROWS 15u
static uint8_t plane_y[W * H]       __attribute__((section(".screen_buffer"), aligned(32)));
static uint8_t plane_vu[W * H / 2u] __attribute__((section(".screen_buffer"), aligned(32)));
static char text[ROWS][COLS + 1];
static uint8_t tint_v = 128, tint_u = 128;
static const uint8_t font[59][5] = {
#include "font.inc"
};
static void screen_line(unsigned row, const char *format, ...) __attribute__((format(printf, 2, 3)));
static void screen_line(unsigned row, const char *format, ...) {
    if (row >= ROWS) return;
    va_list args; va_start(args, format);
    vsnprintf(text[row], sizeof text[row], format, args);
    va_end(args);
}
static void display_idle(void) { for (uint32_t end = apx_ticks() + 16384u; apx_display_status() == APX_DISPLAY_BUSY && !apx_deadline_expired(end);) poll(); }
static void screen_show(void) {
    display_idle();
    if (apx_display_status() != APX_DISPLAY_READY) return;
    memset(plane_y, 0x10, sizeof plane_y);
    for (unsigned i = 0; i < sizeof plane_vu; i += 2) { plane_vu[i] = tint_v; plane_vu[i + 1] = tint_u; }
    for (unsigned row = 0; row < ROWS; ++row)
        for (unsigned column = 0; column < COLS && text[row][column]; ++column) {
            unsigned c = (unsigned char)text[row][column];
            if (c >= 'a' && c <= 'z') c -= 32;
            if (c < 0x20 || c > 0x5a) c = '?';
            const uint8_t *g = font[c - 0x20];
            for (unsigned x = 0; x < 5; ++x)
                for (unsigned y = 0; y < 7; ++y)
                    if (g[x] & (1u << y)) {
                        uint8_t *p = plane_y + (row * 16u + 1u + y * 2u) * W + 4u + column * 12u + x * 2u;
                        p[0] = p[1] = p[W] = p[W + 1] = 255;
                    }
        }
    (void)apx_display_blit_nv21(0, 0, W, H, plane_y, plane_vu, W);
    display_idle();
}

/* ------------------------------------------------------------------ the experiment */
static struct pst_snapshot found, started, leaving;
static struct pst_job last;                    /* the latest press */
static struct pst_pattern_info pattern_info;
static unsigned runs, aborted, total_printed, total_fed;
static char run_lines[MAX_RUNS][320];
static unsigned bit_of(const struct pst_snapshot *s, unsigned kind, const struct pst_pin *pin) { return (s->pins[kind][pin->bank] >> pin->bit) & 1u; }
struct stats { unsigned n, failed, lowest, highest, mean10; };
static struct stats stats_of(const uint16_t *v, const int8_t *e, unsigned count) {
    struct stats s = {0, 0, 0xffff, 0, 0};
    unsigned sum = 0;
    for (unsigned i = 0; i < count; ++i) {
        if (e[i]) { ++s.failed; continue; }
        ++s.n; sum += v[i];
        if (v[i] < s.lowest) s.lowest = v[i];
        if (v[i] > s.highest) s.highest = v[i];
    }
    if (s.n) s.mean10 = (sum * 10u + s.n / 2u) / s.n;
    return s;
}
static void say_series(const char *label, const uint16_t *v, const int8_t *e, unsigned count) {
    char line[200]; unsigned n = (unsigned)snprintf(line, sizeof line, "%s:", label);
    for (unsigned i = 0; i < count && n < sizeof line; ++i)
        n += e[i] ? (unsigned)snprintf(line + n, sizeof line - n, " E%d", e[i]) : (unsigned)snprintf(line + n, sizeof line - n, " %u", v[i]);
    say(0, "%s", line);
}
static const char *phase_text(unsigned p, char *buffer) {    /* "PD0 PE10 PA3 PE11" levels as four digits */
    buffer[0] = (char)('0' + (p & 1u)); buffer[1] = (char)('0' + ((p >> 1) & 1u)); buffer[2] = (char)('0' + ((p >> 2) & 1u)); buffer[3] = (char)('0' + ((p >> 3) & 1u));
    buffer[4] = 0;
    return buffer;
}
static unsigned phases_of(const struct pst_snapshot *s) {
    return (s->pins[K_LEVEL][2] & 1u) | (((s->pins[K_LEVEL][3] >> 10) & 1u) << 1) | (((s->pins[K_LEVEL][0] >> 3) & 1u) << 2) | (((s->pins[K_LEVEL][3] >> 11) & 1u) << 3);
}
/* delay20 units to microseconds on the camera: 1.667 us per unit (printer1 measured the stock loops at 1.333x their nominal 1.25 us) */
static unsigned long units_us(uint32_t units) { return (unsigned long)((units * 5u + 1u) / 3u); }

/* Columns of the registers page: found / after SDK start-up / just before the latest press / at its end, PB6 still on / after it. */
static void registers_page(void) {
    static const char bank_letter[PST_BANKS] = {'A', 'B', 'D', 'E'};
    page_length[1] = 0;
    const int have = runs > 0, inside = have && last.supply_raised;
    say(1, "printer4 build %s: registers (page 2 of 2). Columns: found / after SDK start-up%s", APX_BUILD_ID,
        inside ? " / before press / end of motion (PB6 on) / after press" : have ? " / before press / after press (refused: PB6 not raised)" : "");
    say(1, "found = at the top of main: after the BootROM loader and the SDK's clock, cache and watchdog set-up, nothing else");
    for (unsigned i = 0; i < PST_PINS; ++i) {
        const struct pst_pin *p = &pst_pins[i];
        char line[200]; unsigned n = (unsigned)snprintf(line, sizeof line, "%-10s", p->name);
        const struct pst_snapshot *col[5] = {&found, &started, &last.before, &last.during, &last.after};
        static const char *const tag[5] = {"found", "start", "before", "end", "after"};
        for (unsigned c = 0; c < 5; ++c) {
            if ((c >= 2 && !have) || (c == 3 && !inside)) continue;
            const struct pst_snapshot *s = col[c];
            n += (unsigned)snprintf(line + n, sizeof line - n, " | %s %u %s pu%u fh%u f%u%u", tag[c], bit_of(s, K_LEVEL, p), bit_of(s, K_DIR, p) ? "in " : "out",
                                    bit_of(s, K_PULLUP, p), bit_of(s, K_FORCE_HIGH, p), bit_of(s, K_8100, p), bit_of(s, K_8140, p));
        }
        say(1, "%s", line);
    }
    for (unsigned k = 0; k < PST_KINDS; ++k) {
        char line[220]; unsigned n = (unsigned)snprintf(line, sizeof line, "%04x %s", pst_kind_base[k], pst_kind_name[k]);
        for (unsigned b = 0; b < PST_BANKS; ++b) {
            n += (unsigned)snprintf(line + n, sizeof line - n, " %c %04lx %04lx", bank_letter[b], (unsigned long)found.pins[k][b], (unsigned long)started.pins[k][b]);
            if (have) n += (unsigned)snprintf(line + n, sizeof line - n, " %04lx", (unsigned long)last.before.pins[k][b]);
            if (inside) n += (unsigned)snprintf(line + n, sizeof line - n, " %04lx", (unsigned long)last.during.pins[k][b]);
            if (have) n += (unsigned)snprintf(line + n, sizeof line - n, " %04lx", (unsigned long)last.after.pins[k][b]);
        }
        say(1, "%s", line);
    }
    for (unsigned i = 0; i < PST_OTHERS; ++i) {
        const uint16_t reg = pst_other_regs[i];
        char line[100]; unsigned n = (unsigned)snprintf(line, sizeof line, "%04x %08lx %08lx", reg, (unsigned long)found.other[i], (unsigned long)started.other[i]);
        if (have) n += (unsigned)snprintf(line + n, sizeof line - n, " %08lx", (unsigned long)last.before.other[i]);
        if (inside) n += (unsigned)snprintf(line + n, sizeof line - n, " %08lx", (unsigned long)last.during.other[i]);
        if (have) snprintf(line + n, sizeof line - n, " %08lx", (unsigned long)last.after.other[i]);
        say(1, "%s", line);
    }
}

/* Differences between before and after the latest press, and between found and now on the pins that must end as found. */
static unsigned unexplained_after_run, forbidden_moved;
static void compare_states(void) {
    unexplained_after_run = forbidden_moved = 0;
    pst_snapshot(&leaving);
    for (unsigned k = 0; k < PST_KINDS; ++k)
        for (unsigned b = 0; b < PST_BANKS; ++b) {
            /* may differ across a press: PA7's and PA6's level bits as read (inputs during the press), the screen's pins PE1..PE4 */
            const uint32_t meant = b == 0 ? (k == K_LEVEL ? 0x00c0u : 0u) : b == 3 ? 0x001eu : 0u;
            if (runs && ((last.before.pins[k][b] ^ last.after.pins[k][b]) & ~meant)) ++unexplained_after_run;
            /* must equal what was found: PA3 PA6; PB0 PB1 PB5 PB6; PD0 PD13 PD15; PE10 PE11 PE15 (they move during a press and are put back) */
            const uint32_t keep = b == 0 ? 0x0048u : b == 1 ? 0x0063u : b == 2 ? 0xa001u : 0x8c00u;
            if ((found.pins[k][b] ^ leaving.pins[k][b]) & keep) ++forbidden_moved;
        }
    if (runs)
        for (unsigned i = 0; i < PST_OTHERS; ++i) {
            const uint16_t reg = pst_other_regs[i];
            const int moving = reg == 0x9170 || reg == 0x9178 || reg == 0x908c || reg == 0x880c;
            if (!moving && last.before.other[i] != last.after.other[i]) ++unexplained_after_run;
        }
}

static const char *short_outcome(enum pst_outcome o) {
    switch (o) {
    case PST_DONE: return "DONE"; case PST_PAPER_OUT: return "PAPER RAN OUT"; case PST_CAPPED: return "TIME CAP";
    case PST_REFUSED_NO_PAPER: return "REFUSED: NO PAPER"; case PST_REFUSED_HOT: return "REFUSED: HOT";
    case PST_REFUSED_THERM: return "REFUSED: THERMISTOR"; case PST_REFUSED_PATTERN: return "REFUSED: PATTERN";
    case PST_STOPPED_HOT: return "STOPPED: HOT"; case PST_STOPPED_THERM: return "STOPPED: THERMISTOR";
    case PST_STOPPED_BUDGET: return "STOPPED: BUDGET"; case PST_STOPPED_STROBE: return "STOPPED: STROBE";
    default: return "REFUSED: PINS";
    }
}

static void results_page(const char *state) {
    const struct pst_pin *strobe = &pst_pins[1], *supply = &pst_pins[0], *latch = &pst_pins[2];
    char p4[5], p4b[5];
    page_length[0] = 0;
    say(0, "printer4 build %s: results (page 1 of 2; UP, BACK, M or SHUTTER prints the other page)", APX_BUILD_ID);
    say(0, "state: %s", state);
    say(0, "pattern: %u lines x %u dots, %u dark pixels, %u dot-passes heated = %u%% of all (limit %u%%)", PST_PRINT_LINES, PST_DOTS, pattern_info.dark,
        pattern_info.heated, pattern_info.heated_percent, PST_HEAT_PERCENT_MAX);
    say(0, "limits: pulse <= %u units (%lu us at 1.667 us/unit), <= %u units per line; print cap %u ms, feed cap %u ms, PB6 on <= %u ms; thermistor stop at band 8, "
        "a fall of %u counts from the print's start, a failed read, <= %u or >= %u; watchdog selector %u manual while PB6 is on",
        PST_STROBE_UNITS_MAX, units_us(PST_STROBE_UNITS_MAX), PST_LINE_UNITS_MAX, PST_PRINT_CAP_MS, PST_MOTION_CAP_MS, PST_SUPPLY_CAP_MS, PST_THERM_RISE_MAX,
        PST_THERM_SHORT, PST_THERM_OPEN, PST_WINDOW_WATCHDOG);
    say(0, "found: PB6 %u %s; PA9 %u %s (now %u); PB5 latch %u %s; phases %s", bit_of(&found, K_LEVEL, supply), bit_of(&found, K_DIR, supply) ? "INPUT" : "output",
        bit_of(&found, K_LEVEL, strobe), bit_of(&found, K_DIR, strobe) ? "input" : "output", (unsigned)pst_strobe_reads_high(),
        bit_of(&found, K_LEVEL, latch), bit_of(&found, K_DIR, latch) ? "INPUT" : "output", phase_text(phases_of(&found), p4));
    for (unsigned i = 0; i < runs && i < MAX_RUNS; ++i) say(0, "%s", run_lines[i]);
    if (runs) {
        const struct pst_job *j = &last;
        say(0, "latest press (%u): %s, outcome: %s", runs, j->print ? "PRINT" : "FEED", pst_outcome_name[j->outcome]);
        if (j->outcome == PST_REFUSED_PINS || j->outcome == PST_REFUSED_PATTERN) say(0, "  REFUSED before PB6: %s. Nothing was raised or moved.", j->why);
        if (j->supply_raised) {
            say(0, "  PB6 on for %lu us; paper PA7 (0 = paper): supply off %u, after the stock settle %u, end of motion %u, after PB6 low %u",
                (unsigned long)ticks_us(j->t_off - j->t_on), j->paper_off, j->paper_on, j->paper_end, j->paper_after);
            if (!j->paper_on) say(0, "  thermistor at the job's start (stock 0x0204af68): %s%u, band %u", j->therm_on_err ? "ERROR " : "", j->therm_on, j->band_on);
            if (j->print && !j->paper_on && j->outcome != PST_REFUSED_HOT && j->outcome != PST_REFUSED_THERM) {
                say(0, "  print: %u/%u lines in %lu us (%lu us per line), %u half-steps (print flag %u first), %u half-line paper checks",
                    j->lines_printed, PST_PRINT_LINES, (unsigned long)ticks_us(j->t_print_end - j->t_print_start),
                    (unsigned long)(j->lines_printed ? ticks_us(j->t_print_end - j->t_print_start) / j->lines_printed : 0u), j->half_steps_print, j->print_flag_first,
                    j->paper_halflines_checked);
                say(0, "  strobes: %u pulses (%u passes per line), %lu units = %lu us total on the camera; max pulse %lu units = %lu us; max per line %lu units = %lu us; "
                    "%lu dot-strobes; base count %u (band %u at the print's start, thermistor %u)",
                    j->strobes, 2u * PST_PASSES, (unsigned long)j->strobe_units, units_us(j->strobe_units), (unsigned long)j->strobe_units_max, units_us(j->strobe_units_max),
                    (unsigned long)j->line_units_max, units_us(j->line_units_max), (unsigned long)j->dot_strobes, j->base_count, j->band_print, j->therm_print);
                say(0, "  thermistor after each line: %u reads, min %u max %u last %u%s", j->therm_line_reads, j->therm_line_min, j->therm_line_max, j->therm_line_last,
                    j->strobes_refused ? "; STROBE HELPER REFUSED (PB6 low or PA9 not an output)" : "");
            }
            if (j->t_feed_start) say(0, "  feed: %u/%u lines, %u half-steps (feed index %u first, %u next) in %lu us",
                                     j->lines_fed, j->asked_feed, j->half_steps_feed, j->feed_index_first, j->feed_index_next, (unsigned long)ticks_us(j->t_feed_end - j->t_feed_start));
            say(0, "  end of motion, PB6 on: phases %s, PA9 %lu, PB5 %lu, PD13 %lu, PD15 %lu, I2C 9094 %08lx, 8348 %08lx; after the off writes: phases %s, PB6 %lu; "
                "watchdog 880c before %08lx, end %08lx, after %08lx",
                phase_text(phases_of(&j->during), p4), (unsigned long)((j->during.pins[K_LEVEL][0] >> 9) & 1u), (unsigned long)((j->during.pins[K_LEVEL][1] >> 5) & 1u),
                (unsigned long)((j->during.pins[K_LEVEL][2] >> 13) & 1u), (unsigned long)((j->during.pins[K_LEVEL][2] >> 15) & 1u),
                (unsigned long)pst_other(&j->during, 0x9094), (unsigned long)pst_other(&j->during, 0x8348), phase_text(j->phases_after_off, p4b),
                (unsigned long)(j->pb6_after_off >> 6), (unsigned long)pst_other(&j->before, 0x880c), (unsigned long)pst_other(&j->during, 0x880c),
                (unsigned long)pst_other(&j->after, 0x880c));
            say(0, "  after the press: PA9 %u, PB5 %lu, PD13 %lu, PD15 %lu, I2C 9094 %08lx (before %08lx), 8348 %08lx (before %08lx)", j->pa9_after,
                (unsigned long)((j->after.pins[K_LEVEL][1] >> 5) & 1u), (unsigned long)((j->after.pins[K_LEVEL][2] >> 13) & 1u), (unsigned long)((j->after.pins[K_LEVEL][2] >> 15) & 1u),
                (unsigned long)pst_other(&j->after, 0x9094), (unsigned long)pst_other(&j->before, 0x9094), (unsigned long)pst_other(&j->after, 0x8348), (unsigned long)pst_other(&j->before, 0x8348));
        }
        if (j->pins_set_up) {
            say_series("  thermistor, supply off, before", j->therm_before, j->therm_before_err, PST_READS_OFF);
            say_series("  thermistor, supply off, after ", j->therm_after, j->therm_after_err, PST_READS_OFF);
        }
        say(0, "  after the press against before it: %u unexplained register differences; pins that must end as found: %s",
            unexplained_after_run, forbidden_moved ? "CHANGED" : "unchanged");
    }
    say(0, "since launch: %u lines printed, %u fed. PB6 now %u, PA9 now %u, phases now %s. PRINT held 1 s: print %u lines + feed %u; DOWN held 1 s: feed %u; POWER held 3 s: off.",
        total_printed, total_fed, (unsigned)pst_supply_high(), (unsigned)pst_strobe_reads_high(), phase_text(pst_phases_now(), p4), PST_PRINT_LINES, PST_POST_FEED_LINES,
        PST_FEED_LONG_LINES);
}

static void screen_intro(void) {
    screen_line(2, "PRINT 1S: TEST PRINT");
    screen_line(3, " %u LINES + FEED %u", PST_PRINT_LINES, PST_POST_FEED_LINES);
    screen_line(4, "DOWN 1S: FEED %u LINES", PST_FEED_LONG_LINES);
}

static void run_once(unsigned print, const char *key) {
    for (unsigned r = 5; r < 13; ++r) text[r][0] = 0;
    if (print) { screen_line(5, "PRINTING %u LINES...", PST_PRINT_LINES); screen_line(6, "THEN FEED %u", PST_POST_FEED_LINES); }
    else screen_line(5, "FEEDING %u LINES...", PST_FEED_LONG_LINES);
    tint_v = tint_u = 128;
    screen_show();
    display_idle();                                  /* no screen transfer during the job */
    printf("printer4: press %u (%s): %s now; UART silent until it ends\n", runs + 1u, key, print ? "test print" : "feed");
    flush_uart();
    pst_job(&last, print, print ? PST_POST_FEED_LINES : PST_FEED_LONG_LINES);
    ++runs;
    total_printed += last.lines_printed;
    total_fed += last.lines_fed;
    compare_states();
    const struct pst_job *j = &last;
    const struct stats before = stats_of(j->therm_before, j->therm_before_err, PST_READS_OFF), after = stats_of(j->therm_after, j->therm_after_err, PST_READS_OFF);
    if (runs <= MAX_RUNS)
        snprintf(run_lines[runs - 1u], sizeof run_lines[0], "press %u at %lu ms, %s: %s; printed %u, fed %u/%u; %u strobes, %lu us, max %lu us; PB6 on %lu us; paper off %u on %u end %u; therm %u.%u -> %u.%u, on %u, lines %u..%u",
                 runs, (unsigned long)ms_now(), key, pst_outcome_name[j->outcome], j->lines_printed, j->lines_fed, j->asked_feed, j->strobes, units_us(j->strobe_units),
                 units_us(j->strobe_units_max), (unsigned long)(j->supply_raised ? ticks_us(j->t_off - j->t_on) : 0u), j->paper_off, j->paper_on, j->paper_end,
                 before.mean10 / 10u, before.mean10 % 10u, after.mean10 / 10u, after.mean10 % 10u, j->therm_on, j->therm_line_min, j->therm_line_max);
    screen_line(5, "%u: %s", runs, short_outcome(j->outcome));
    screen_line(6, "PRINTED %u FED %u", j->lines_printed, j->lines_fed);
    screen_line(7, "STROBES %u MAX %luUS", j->strobes, units_us(j->strobe_units_max));
    screen_line(8, "HEAT %lu MS BAND %u", units_us(j->strobe_units) / 1000u, j->band_print);
    screen_line(9, "PAPER OFF%u ON%u END%u", j->paper_off, j->paper_on, j->paper_end);
    screen_line(10, "TH %u>%u ON %u", before.mean10 / 10u, after.mean10 / 10u, j->therm_on == 0xffff ? 0u : j->therm_on);
    if (j->outcome == PST_REFUSED_PINS)
        screen_line(10, "BAD:%s%s%s%s", j->refused & PST_BAD_SUPPLY ? " PB6" : "", j->refused & PST_BAD_STROBE ? " PA9" : "", j->refused & PST_BAD_MOTOR ? " MOTOR" : "",
                    j->refused & PST_BAD_LATCH ? " PB5" : "");
    char p4[5];
    screen_line(11, "NOW PB6 %u PA9 %u PH %s", (unsigned)pst_supply_high(), (unsigned)pst_strobe_reads_high(), phase_text(pst_phases_now(), p4));
    screen_line(12, "DIFF %u, FIXED PINS %s", unexplained_after_run, forbidden_moved ? "MOVED" : "SAME");
    if (j->outcome != PST_DONE || unexplained_after_run || forbidden_moved || pst_supply_high() || pst_phases_now() || pst_strobe_reads_high()) { tint_v = 200; tint_u = 100; }
    screen_show();
    registers_page();
    results_page(j->outcome == PST_DONE ? "done" : pst_outcome_name[j->outcome]);
    printf("printer4: pages of %u and %u bytes (the SDK's log ring holds 4096: the results page, printed last, is whole)\n", page_length[1], page_length[0]);
    print_page(1);
    print_page(0);
}

int main(void) {
    pst_snapshot(&found);                               /* before anything else: reads only */
    if (!apx_uart_init(115200, 6, -1)) apx_uart_console_enable(1);
    printf("PRINTER4: main\n"); flush_uart();
    apx_usb_init();
    apx_buttons_init();
    apx_display_init();
    for (uint32_t end = apx_ticks() + 3u * 32768u; apx_display_status() != APX_DISPLAY_READY;) {
        poll();
        if (apx_display_status() == APX_DISPLAY_ERROR) { printf("display init failed\n"); break; }
        if (apx_deadline_expired(end)) { printf("display init timed out\n"); break; }
    }
    wait_ms(50);
    pst_snapshot(&started);
    pst_pattern_figures(&pattern_info);

    screen_line(0, "PRINTER4 %.14s", APX_BUILD_ID);
    const struct pst_pin *supply = &pst_pins[0];
    if (pst_supply_high() || bit_of(&found, K_LEVEL, supply)) {
        aborted = 1;                                    /* nothing on the printer side is written but PA9 low */
        pst_strobe_low();                               /* printer4: PA9 high is the heating state (NOTES.md); with PB6 high it must not stay high */
        screen_line(1, "ABORT: PB6 HIGH");
        screen_line(2, "PA9 DRIVEN LOW, NO KEY WORKS");
        tint_v = 200; tint_u = 100;
    } else {
        pst_strobe_low();
        const char *why;
        const unsigned bad = pst_check(&why);
        screen_line(1, "PA9 %u>%u %s%s", bit_of(&found, K_LEVEL, &pst_pins[1]), (unsigned)pst_strobe_reads_high(), (apx_spr_read(0x8040) >> 9) & 1u ? "IN?" : "OUT",
                    bad ? " NOT READY" : " READY");
        screen_intro();
        screen_line(6, "PATTERN HEAT %u%%%s", pattern_info.heated_percent, pattern_info.ok ? "" : " TOO DARK");
        screen_line(7, "MAX PULSE %luUS", units_us(PST_STROBE_UNITS_MAX));
        if (bad) {
            screen_line(8, "BAD:%s%s%s%s", bad & PST_BAD_SUPPLY ? " PB6" : "", bad & PST_BAD_STROBE ? " PA9" : "", bad & PST_BAD_MOTOR ? " MOTOR" : "",
                        bad & PST_BAD_LATCH ? " PB5" : "");
            screen_line(9, "PRESSES WILL BE REFUSED");
            printf("printer4: not ready: %s\n", why);
            tint_v = 200; tint_u = 100;
        }
    }
    screen_line(13, "UP/BACK/M: LOG PAGE");
    screen_line(14, "POWER 3S = OFF");
    screen_show();
    compare_states();
    registers_page();
    results_page(aborted ? "ABORT: PB6 reads high; PA9 driven low, nothing else written, no key does anything" : "waiting for PRINT (test print) or DOWN (feed) held 1 s");
    print_page(1);
    print_page(0);

    uint32_t power_since = 0, feed_since = 0, last_end = 0, last_state = 0;
    unsigned power_armed = 0, power_holding = 0, feed_armed = 0, feed_holding = 0, feed_key = 0, next_page = 1, said_wait = 0;
    const uint32_t feed_keys = APX_BUTTON_PRINT | APX_BUTTON_DOWN, page_keys = APX_BUTTON_UP | APX_BUTTON_EXIT | APX_BUTTON_MODE | APX_BUTTON_SHUTTER;
    for (;;) {
        poll();
        struct apx_buttons_info keys;
        apx_buttons_get_info(&keys);
        const int power = (keys.state & APX_BUTTON_POWER) != 0;
        const uint32_t feed = keys.state & feed_keys;
        if (!power) { power_armed = 1; power_holding = 0; }
        else if (power_armed) {
            if (!power_holding) { power_holding = 1; power_since = ms_now(); }
            else if (ms_now() - power_since >= POWER_OFF_MS) {
                printf("power off requested\n");
                (void)apx_power_off();
                power_holding = 0; power_armed = 0;
            }
        }
        /* PRINT or DOWN (one of them, alone) held 1 s, all feed keys released since the last press, 5 s after the last press ended */
        if (!feed) { feed_armed = 1; feed_holding = 0; said_wait = 0; }
        else if (feed_armed && !aborted) {
            if (feed != APX_BUTTON_PRINT && feed != APX_BUTTON_DOWN) { feed_armed = 0; feed_holding = 0; }     /* both at once: ignored until released */
            else if (!feed_holding || feed != feed_key) { feed_holding = 1; feed_key = feed; feed_since = ms_now(); }
            else if (ms_now() - feed_since >= HOLD_MS) {
                if (runs && ms_now() - last_end < REPEAT_MS) {
                    if (!said_wait) { printf("printer4: ignored, the last press ended %lu ms ago (5000 needed); release and hold again\n", (unsigned long)(ms_now() - last_end)); said_wait = 1; }
                    feed_armed = 0;
                } else {
                    feed_armed = 0; feed_holding = 0;
                    run_once(feed_key == APX_BUTTON_PRINT, feed_key == APX_BUTTON_DOWN ? "DOWN" : "PRINT");
                    last_end = ms_now();
                }
            }
        }
        const uint32_t pages = keys.state & page_keys;
        if (pages && !(last_state & page_keys)) {
            printf("---- printer4, page %u of 2, repeated ----\n", next_page + 1u);
            print_page(next_page);
            next_page ^= 1u;
        }
        last_state = keys.state;
    }
}
