/* printer3: printer step 3 on the Vision Print Camera 211646. RAM image, loaded like the DOOM build.
 *
 *   1. record the printer pins' registers as this image finds them, and after the SDK's start-up (as printer1 and printer2);
 *   2. stop for good if the head supply PB6 reads high: nothing on the printer side is ever written then;
 *   3. drive the strobe PA9 low (as printer1) and check the conditions for a feed (pst_check: PB6, PA9 and the four motor phases low
 *      outputs);
 *   4. PRINT held 1 s: feed PST_FEED_SHORT_LINES lines; DOWN held 1 s: feed PST_FEED_LONG_LINES lines (printer_stock.c, pst_feed): PB6 on,
 *      the stock waits, paper and thermistor as the stock print job (refused without paper or at band 8), the stock motor sequence and
 *      timing, phases low, PB6 low. At most PST_LINES_MAX lines and PST_MOTION_CAP_MS of motion per press, 5 s between presses;
 *   5. report on the screen, the USB log (tools/apxd.py logs) and the UART. UP, BACK, M or SHUTTER prints the other log page; POWER held
 *      3 s powers off.
 *
 * The strobe is never raised; the latch PB5, the head clock PD13 and data PD15 are never written.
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
static struct pst_feed last;                   /* the latest press */
static unsigned runs, aborted, total_lines;
static char run_lines[MAX_RUNS][170];
static unsigned bit_of(const struct pst_snapshot *s, unsigned kind, const struct pst_pin *pin) { return (s->pins[kind][pin->bank] >> pin->bit) & 1u; }
static uint32_t other(const struct pst_snapshot *s, uint16_t reg) {
    for (unsigned i = 0; i < PST_OTHERS; ++i) if (pst_other_regs[i] == reg) return s->other[i];
    return 0xdeadbeefu;
}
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

/* Columns of the registers page: found / after SDK start-up / just before the latest press / at its end, PB6 still on / after it. */
static void registers_page(void) {
    static const char bank_letter[PST_BANKS] = {'A', 'B', 'D', 'E'};
    page_length[1] = 0;
    const int have = runs > 0, inside = have && last.supply_raised;
    say(1, "printer3 build %s: registers (page 2 of 2). Columns: found / after SDK start-up%s", APX_BUILD_ID,
        inside ? " / before press / end of press (PB6 on, last phase held) / after press" : have ? " / before press / after press (refused: PB6 not raised)" : "");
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
            /* must equal what was found: PA3 PA6; PB0 PB1 PB5 PB6; PD0 PD13 PD15; PE10 PE11 PE15 (the phases move during a feed and end low) */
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

static void results_page(const char *state) {
    const struct pst_pin *strobe = &pst_pins[1], *supply = &pst_pins[0];
    char p4[5], p4b[5];                          /* two buffers: two phase texts in one line */
    page_length[0] = 0;
    say(0, "printer3 build %s: results (page 1 of 2; UP, BACK, M or SHUTTER prints the other page)", APX_BUILD_ID);
    say(0, "state: %s. Limits: %u lines and %u ms of motion per press, PB6 on at most %u ms, 5 s between presses; watchdog selector %u manual while PB6 is on, fed once per line",
        state, PST_LINES_MAX, PST_MOTION_CAP_MS, PST_SUPPLY_CAP_MS, PST_WINDOW_WATCHDOG);
    say(0, "stock timing: half-step then delay500(%u), delay500(%u) after every four (one line), delay500(%u) after the supply routine; table PD0 PE10 PA3 PE11: 1010 0010 0110 0100 0101 0001 1001 1000",
        PST_HALF_STEP_UNITS, PST_LINE_PAUSE_UNITS, PST_SUPPLY_SETTLE_UNITS);
    say(0, "PB6 supply: found level %u %s; PA9 strobe: found level %u %s, now level %u %s; phases found %s", bit_of(&found, K_LEVEL, supply), bit_of(&found, K_DIR, supply) ? "INPUT" : "output",
        bit_of(&found, K_LEVEL, strobe), bit_of(&found, K_DIR, strobe) ? "input" : "output", (unsigned)pst_strobe_reads_high(), (apx_spr_read(0x8040) >> 9) & 1u ? "INPUT" : "output",
        phase_text((bit_of(&found, K_LEVEL, &pst_pins[5])) | (bit_of(&found, K_LEVEL, &pst_pins[6]) << 1) | (bit_of(&found, K_LEVEL, &pst_pins[7]) << 2) | (bit_of(&found, K_LEVEL, &pst_pins[8]) << 3), p4));
    for (unsigned i = 0; i < runs && i < MAX_RUNS; ++i) say(0, "%s", run_lines[i]);
    if (runs) {
        const struct pst_feed *f = &last;
        say(0, "latest press (%u): %u lines asked, outcome: %s", runs, f->asked, pst_outcome_name[f->outcome]);
        if (f->outcome == PST_REFUSED_PINS) say(0, "  REFUSED before PB6: %s. Nothing was raised or moved.", f->why);
        if (f->supply_raised) {
            say(0, "  PB6 on for %lu us; motion %lu us for %u lines (%u half-steps, table index %u first, %u next)%s; %lu watchdog feeds",
                (unsigned long)ticks_us(f->t_off - f->t_on), (unsigned long)ticks_us(f->t_motion_end - f->t_motion_start), f->lines, f->half_steps, f->first_index,
                f->next_index, f->lines ? "" : " (no motion)", (unsigned long)f->watchdog_feeds);
            if (f->lines) say(0, "  per line %lu us (stock: 4 x delay500(50) + delay500(120) = 320 units; 10.0 ms nominal, 13.3 ms at the measured 1.333x)",
                              (unsigned long)(ticks_us(f->t_motion_end - f->t_motion_start) / f->lines));
            unsigned first_one = 0xffff;
            for (unsigned i = 0; i < f->lines && i < PST_LINE_LOG; ++i) if (f->paper_line[i]) { first_one = i; break; }
            say(0, "  paper PA7 (0 = paper): supply off %u; after the stock settle %u; after each line: %s%u; end of motion %u; after PB6 low %u",
                f->paper_off, f->paper_on, first_one == 0xffff ? "all 0, lines " : "first 1 after line ", first_one == 0xffff ? f->lines : first_one + 1u, f->paper_end, f->paper_after);
            if (!f->paper_on) say(0, "  thermistor with supply on (stock 0x0204af68): %s%u, stock band %u%s", f->therm_on_err ? "ERROR " : "", f->therm_on, f->therm_band, f->therm_band == 8 ? " = refused" : "");
            say(0, "  end of press, PB6 still on: phases %s (last one held as stock); after the phases-off write %s; PB6 read back after the write %lu",
                phase_text(((f->during.pins[K_LEVEL][2]) & 1u) | (((f->during.pins[K_LEVEL][3] >> 10) & 1u) << 1) | (((f->during.pins[K_LEVEL][0] >> 3) & 1u) << 2) | (((f->during.pins[K_LEVEL][3] >> 11) & 1u) << 3), p4),
                phase_text(f->phases_after_off, p4b), (unsigned long)(f->pb6_after_off >> 6));
            say(0, "  at the end: PA9 level %lu dir %s; PB5 latch %lu; PD13 %lu; PD15 %lu; I2C 9094 %08lx; watchdog 880c before %08lx, end %08lx, after %08lx",
                (unsigned long)((f->during.pins[K_LEVEL][0] >> 9) & 1u), (f->during.pins[K_DIR][0] >> 9) & 1u ? "IN" : "out", (unsigned long)((f->during.pins[K_LEVEL][1] >> 5) & 1u),
                (unsigned long)((f->during.pins[K_LEVEL][2] >> 13) & 1u), (unsigned long)((f->during.pins[K_LEVEL][2] >> 15) & 1u), (unsigned long)other(&f->during, 0x9094),
                (unsigned long)other(&f->before, 0x880c), (unsigned long)other(&f->during, 0x880c), (unsigned long)other(&f->after, 0x880c));
        }
        if (f->pins_set_up) {
            say_series("  thermistor, supply off, before", f->therm_before, f->therm_before_err, PST_READS_OFF);
            say_series("  thermistor, supply off, after ", f->therm_after, f->therm_after_err, PST_READS_OFF);
        }
        say(0, "  after the press against before it: %u unexplained register differences; pins that must end as found: %s",
            unexplained_after_run, forbidden_moved ? "CHANGED" : "unchanged");
    }
    say(0, "total lines fed since launch: %u. PB6 now %u, PA9 now %u, phases now %s. PRINT held 1 s: %u lines; DOWN held 1 s: %u lines; POWER held 3 s: power off.",
        total_lines, (unsigned)pst_supply_high(), (unsigned)pst_strobe_reads_high(), phase_text(pst_phases_now(), p4), PST_FEED_SHORT_LINES, PST_FEED_LONG_LINES);
}

static void screen_intro(void) {
    screen_line(2, "PRINT 1S: FEED %u LINES", PST_FEED_SHORT_LINES);
    screen_line(3, "DOWN 1S: FEED %u LINES", PST_FEED_LONG_LINES);
    screen_line(4, "STROBE PA9 LOW: NO HEAT");
}

static void run_once(unsigned lines, const char *key) {
    for (unsigned r = 5; r < 13; ++r) text[r][0] = 0;
    screen_line(5, "FEEDING %u LINES...", lines);
    tint_v = tint_u = 128;
    screen_show();
    display_idle();                                  /* no screen transfer during the feed */
    printf("printer3: press %u (%s): feed of %u lines now; UART silent until it ends\n", runs + 1u, key, lines);
    flush_uart();
    pst_feed(&last, lines);                          /* no printing inside */
    ++runs;
    total_lines += last.lines;
    compare_states();
    const struct pst_feed *f = &last;
    const struct stats before = stats_of(f->therm_before, f->therm_before_err, PST_READS_OFF), after = stats_of(f->therm_after, f->therm_after_err, PST_READS_OFF);
    const unsigned motion_ms = (unsigned)(ticks_us(f->t_motion_end - f->t_motion_start) / 1000u);
    if (runs <= MAX_RUNS)
        snprintf(run_lines[runs - 1u], sizeof run_lines[0], "press %u at %lu ms, %s: %s; %u/%u lines, %u half-steps, motion %u ms, PB6 on %lu us; paper off %u on %u end %u; therm %u.%u -> %u.%u, on %u",
                 runs, (unsigned long)ms_now(), key, pst_outcome_name[f->outcome], f->lines, f->asked, f->half_steps, motion_ms,
                 (unsigned long)(f->supply_raised ? ticks_us(f->t_off - f->t_on) : 0u), f->paper_off, f->paper_on, f->paper_end,
                 before.mean10 / 10u, before.mean10 % 10u, after.mean10 / 10u, after.mean10 % 10u, f->therm_on);
    screen_line(5, "%u: %s", runs, f->outcome == PST_FED ? "FED" : f->outcome == PST_PAPER_OUT ? "PAPER RAN OUT" : f->outcome == PST_CAPPED ? "TIME CAP" :
                f->outcome == PST_REFUSED_NO_PAPER ? "REFUSED: NO PAPER" : f->outcome == PST_REFUSED_HOT ? "REFUSED: HOT" : "REFUSED: PINS");
    screen_line(6, "LINES %u/%u STEPS %u", f->lines, f->asked, f->half_steps);
    screen_line(7, "MOTION %u MS", motion_ms);
    screen_line(8, "PAPER OFF%u ON%u END%u", f->paper_off, f->paper_on, f->paper_end);
    screen_line(9, "TH %u>%u ON %u", before.mean10 / 10u, after.mean10 / 10u, f->therm_on == 0xffff ? 0u : f->therm_on);
    screen_line(10, "TOTAL %u LINES", total_lines);
    if (f->outcome == PST_REFUSED_PINS)
        screen_line(10, "BAD:%s%s%s", f->refused & PST_BAD_SUPPLY ? " PB6" : "", f->refused & PST_BAD_STROBE ? " PA9" : "", f->refused & PST_BAD_MOTOR ? " MOTOR PIN" : "");
    char p4[5];
    screen_line(11, "NOW PB6 %u PA9 %u PH %s", (unsigned)pst_supply_high(), (unsigned)pst_strobe_reads_high(), phase_text(pst_phases_now(), p4));
    screen_line(12, "DIFF %u, FIXED PINS %s", unexplained_after_run, forbidden_moved ? "MOVED" : "SAME");
    if (f->outcome != PST_FED || unexplained_after_run || forbidden_moved || pst_supply_high() || pst_phases_now()) { tint_v = 200; tint_u = 100; }
    screen_show();
    registers_page();
    results_page(f->outcome == PST_FED ? "fed" : pst_outcome_name[f->outcome]);
    printf("printer3: pages of %u and %u bytes (the SDK's log ring holds 4096: the results page, printed last, is whole)\n", page_length[1], page_length[0]);
    print_page(1);
    print_page(0);
}

int main(void) {
    pst_snapshot(&found);                               /* before anything else: reads only */
    if (!apx_uart_init(115200, 6, -1)) apx_uart_console_enable(1);
    printf("PRINTER3: main\n"); flush_uart();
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

    screen_line(0, "PRINTER3 %.14s", APX_BUILD_ID);
    const struct pst_pin *supply = &pst_pins[0];
    if (pst_supply_high() || bit_of(&found, K_LEVEL, supply)) {
        aborted = 1;                                    /* nothing on the printer side is ever written */
        screen_line(1, "ABORT: PB6 HIGH");
        screen_line(2, "NOTHING WAS CHANGED");
        tint_v = 200; tint_u = 100;
    } else {
        pst_strobe_low();
        const char *why;
        const unsigned bad = pst_check(&why);
        screen_line(1, "PA9 %u>%u %s%s", bit_of(&found, K_LEVEL, &pst_pins[1]), (unsigned)pst_strobe_reads_high(), (apx_spr_read(0x8040) >> 9) & 1u ? "IN?" : "OUT",
                    bad ? " NOT READY" : " READY");
        screen_intro();
        if (bad) {
            screen_line(6, "BAD:%s%s%s", bad & PST_BAD_SUPPLY ? " PB6" : "", bad & PST_BAD_STROBE ? " PA9" : "", bad & PST_BAD_MOTOR ? " MOTOR PIN" : "");
            screen_line(7, "FEEDS WILL BE REFUSED");
            printf("printer3: not ready: %s\n", why);
            tint_v = 200; tint_u = 100;
        }
    }
    screen_line(13, "UP/BACK/M: LOG PAGE");
    screen_line(14, "POWER 3S = OFF");
    screen_show();
    compare_states();
    registers_page();
    results_page(aborted ? "ABORT: PB6 reads high, nothing written, no key feeds" : "waiting for PRINT or DOWN held 1 s");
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
                    if (!said_wait) { printf("printer3: ignored, the last press ended %lu ms ago (5000 needed); release and hold again\n", (unsigned long)(ms_now() - last_end)); said_wait = 1; }
                    feed_armed = 0;
                } else {
                    feed_armed = 0; feed_holding = 0;
                    run_once(feed_key == APX_BUTTON_DOWN ? PST_FEED_LONG_LINES : PST_FEED_SHORT_LINES, feed_key == APX_BUTTON_DOWN ? "DOWN" : "PRINT");
                    last_end = ms_now();
                }
            }
        }
        const uint32_t pages = keys.state & page_keys;
        if (pages && !(last_state & page_keys)) {
            printf("---- printer3, page %u of 2, repeated ----\n", next_page + 1u);
            print_page(next_page);
            next_page ^= 1u;
        }
        last_state = keys.state;
    }
}
