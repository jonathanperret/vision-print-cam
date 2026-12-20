/* printer2: printer step 2 on the Vision Print Camera 211646. RAM image, loaded like the DOOM build.
 *
 *   1. record the printer pins' registers as this image finds them, and after the SDK's start-up (as printer1);
 *   2. stop for good if the head supply PB6 reads high: nothing on the printer side is ever written then;
 *   3. drive the strobe PA9 low (as printer1) and check the conditions for raising PB6 (pst_check);
 *   4. wait for PRINT held 1 s. Then, once (printer_stock.c, pst_window): thermistor with the supply off, PA7 set up as the stock print job
 *      does, PB6 high, the stock waits, paper sensor and thermistor read with the supply on, PB6 low (at most PST_WINDOW_CAP_MS later,
 *      typically about 2 ms), thermistor again, PA6 and PA7 put back;
 *   5. report on the screen, the USB log (tools/apxd.py logs) and the UART. PRINT held 1 s again repeats it, at most once every 5 s.
 *      Any other key but POWER prints the other log page; POWER held 3 s powers off.
 *
 * The strobe is never raised, the motor phases, the latch PB5, the head clock PD13 and data PD15 are never written.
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
static struct pst_window last;                 /* the latest run */
static unsigned runs, aborted;
static char run_lines[MAX_RUNS][150];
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
    const struct stats s = stats_of(v, e, count);
    if (n < sizeof line && s.n)
        snprintf(line + n, sizeof line - n, "  min %u max %u mean %u.%u (%u failed), stock band %u", s.lowest, s.highest, s.mean10 / 10u, s.mean10 % 10u, s.failed,
                 pst_temperature_band((s.mean10 + 5u) / 10u));
    say(0, "%s", line);
}

/* Columns of the registers page: found / after SDK start-up / just before the latest window / during it (just before PB6 low) / after it. */
static void registers_page(void) {
    static const char bank_letter[PST_BANKS] = {'A', 'B', 'D', 'E'};
    page_length[1] = 0;
    const int have = runs > 0, inside = have && last.ran;
    say(1, "printer2 build %s: registers (page 2 of 2). Columns: found / after SDK start-up%s", APX_BUILD_ID,
        inside ? " / before run / during run (PB6 on) / after run" : have ? " / before run / after run (refused: PB6 not raised)" : "");
    say(1, "found = at the top of main: after the BootROM loader and the SDK's clock, cache and watchdog set-up, nothing else");
    for (unsigned i = 0; i < PST_PINS; ++i) {
        const struct pst_pin *p = &pst_pins[i];
        char line[200]; unsigned n = (unsigned)snprintf(line, sizeof line, "%-10s", p->name);
        const struct pst_snapshot *col[5] = {&found, &started, &last.before, &last.during, &last.after};
        static const char *const tag[5] = {"found", "start", "before", "during", "after"};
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

/* Differences between before and after the latest run, and between found and now on the pins nobody may move. */
static unsigned unexplained_after_run, forbidden_moved;
static void compare_states(void) {
    unexplained_after_run = forbidden_moved = 0;
    pst_snapshot(&leaving);
    for (unsigned k = 0; k < PST_KINDS; ++k)
        for (unsigned b = 0; b < PST_BANKS; ++b) {
            /* may differ across a run: PA7's level bit as read (an input during the run), PA9's bits (driven low at start-up only, so
             * none expected), the screen's pins PE1..PE4 */
            const uint32_t meant = b == 0 ? (k == K_LEVEL ? 0x0080u : 0u) : b == 3 ? 0x001eu : 0u;
            if (runs && ((last.before.pins[k][b] ^ last.after.pins[k][b]) & ~meant)) ++unexplained_after_run;
            /* must equal what was found: PA3 PA6; PB0 PB1 PB5 PB6; PD0 PD13 PD15; PE10 PE11 PE15 (PA6 is the thermistor, put back) */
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
    page_length[0] = 0;
    say(0, "printer2 build %s: results (page 1 of 2; any key but POWER and PRINT prints the other page)", APX_BUILD_ID);
    say(0, "state: %s. Window cap %u ms (software), watchdog selector %u in manual mode during the window", state, PST_WINDOW_CAP_MS, PST_WINDOW_WATCHDOG);
    say(0, "PB6 supply: found level %u %s; PA9 strobe: found level %u %s, now level %u %s", bit_of(&found, K_LEVEL, supply), bit_of(&found, K_DIR, supply) ? "INPUT" : "output",
        bit_of(&found, K_LEVEL, strobe), bit_of(&found, K_DIR, strobe) ? "input" : "output", (unsigned)pst_strobe_reads_high(), (apx_spr_read(0x8040) >> 9) & 1u ? "INPUT" : "output");
    for (unsigned i = 0; i < runs && i < MAX_RUNS; ++i) say(0, "%s", run_lines[i]);
    if (runs) {
        const struct pst_window *w = &last;
        say(0, "latest run (%u):", runs);
        if (!w->ran) say(0, "  REFUSED before PB6: %s. PB6 was not raised.", w->why);
        else {
            say(0, "  PB6 high at tick %lu, first read +%lu us, last read done +%lu us, PB6 low +%lu us (window %lu us, cap %u ms%s); %u reads",
                (unsigned long)w->t_on, (unsigned long)ticks_us(w->t_first_read - w->t_on), (unsigned long)ticks_us(w->t_last_read - w->t_on),
                (unsigned long)ticks_us(w->t_off - w->t_on), (unsigned long)ticks_us(w->t_off - w->t_on), PST_WINDOW_CAP_MS, w->capped ? ", CAP REACHED" : "", w->reads_on);
            say(0, "  stock waits before the first read: delay20(50) + delay20(500) (0x0204af00, 0x0204af50); times are 32768 Hz ticks, +-31 us");
            char line[120]; unsigned n = 0;
            for (unsigned i = 0; i < w->reads_on; ++i) n += (unsigned)snprintf(line + n, sizeof line - n, " %u", w->paper_on[i]);
            say(0, "  paper PA7 (input, no pull, stock 0x0204aee0): supply off just before %u; supply on:%s; just after PB6 low %u", w->paper_off, line, w->paper_after);
            say(0, "  stock meaning (0x0204af54..0x0204af64): 1 = no paper, the job returns 8; 0 = paper, the job goes on");
        }
        if (w->pins_set_up) say_series("  thermistor, supply off, before", w->therm_before, w->therm_before_err, PST_READS_OFF);
        if (w->ran) say_series("  thermistor, supply ON         ", w->therm_on, w->therm_on_err, w->reads_on);
        if (w->pins_set_up) say_series("  thermistor, supply off, after ", w->therm_after, w->therm_after_err, PST_READS_OFF);
        say(0, "  stock bands: <=404 8 (refused, code 9), <=449 7, <=499 6, <=549 5, <=599 4, <=649 3, <=699 2, <=749 1, above 0");
        if (w->ran) {
            say(0, "  during the window: PB6 level %lu; PA9 level %lu dir %s; PB5 latch %lu %s; PD13 clock %lu %s; PD15 data %lu %s; I2C 9094 %08lx",
                (unsigned long)((w->during.pins[K_LEVEL][1] >> 6) & 1u), (unsigned long)((w->during.pins[K_LEVEL][0] >> 9) & 1u), (w->during.pins[K_DIR][0] >> 9) & 1u ? "IN" : "out",
                (unsigned long)((w->during.pins[K_LEVEL][1] >> 5) & 1u), (w->during.pins[K_DIR][1] >> 5) & 1u ? "in" : "out",
                (unsigned long)((w->during.pins[K_LEVEL][2] >> 13) & 1u), (w->during.pins[K_DIR][2] >> 13) & 1u ? "in" : "out",
                (unsigned long)((w->during.pins[K_LEVEL][2] >> 15) & 1u), (w->during.pins[K_DIR][2] >> 15) & 1u ? "in" : "out", (unsigned long)other(&w->during, 0x9094));
            say(0, "  watchdog 880c: before %08lx, during %08lx, after %08lx. PB6 read back after the write: %lu", (unsigned long)other(&w->before, 0x880c),
                (unsigned long)other(&w->during, 0x880c), (unsigned long)other(&w->after, 0x880c), (unsigned long)(w->pb6_after_off >> 6));
        }
        say(0, "  after the run against before it: %u unexplained register differences; pins that must not move, now against found: %s",
            unexplained_after_run, forbidden_moved ? "CHANGED" : "unchanged");
    }
    say(0, "battery: not read (the stock job takes a level from RAM 0x02083d25 at 0x0204af78; it measures nothing around a job)");
    say(0, "PB6 now %u, PA9 now %u. PRINT held 1 s: run (again; 5 s apart). POWER held 3 s: power off.", (unsigned)pst_supply_high(), (unsigned)pst_strobe_reads_high());
}

static void screen_intro(void) {
    screen_line(2, "HOLD PRINT 1S: SUPPLY PB6");
    screen_line(3, "ON <=%uMS, PA9 LOW: NO", PST_WINDOW_CAP_MS);
    screen_line(4, "HEAT, NO MOTOR. READS");
    screen_line(5, "PAPER PA7, THERMISTOR");
}

static void run_once(void) {
    for (unsigned r = 5; r < 13; ++r) text[r][0] = 0;
    screen_line(5, "RUNNING...");
    screen_show();
    display_idle();                                  /* no screen transfer during the window */
    printf("printer2: run %u: supply-on window now; UART silent until it ends\n", runs + 1u);
    flush_uart();
    pst_window(&last);                               /* no printing inside */
    ++runs;
    compare_states();
    const struct pst_window *w = &last;
    const struct stats off = stats_of(w->therm_before, w->therm_before_err, PST_READS_OFF), on = stats_of(w->therm_on, w->therm_on_err, w->reads_on),
                       after = stats_of(w->therm_after, w->therm_after_err, PST_READS_OFF);
    char paper[PST_READS_ON + 1]; unsigned ones = 0;
    for (unsigned i = 0; i < w->reads_on; ++i) { paper[i] = (char)('0' + w->paper_on[i]); ones += w->paper_on[i]; }
    paper[w->reads_on] = 0;
    if (runs <= MAX_RUNS) {
        if (w->ran)
            snprintf(run_lines[runs - 1u], sizeof run_lines[0], "run %u at %lu ms: PB6 on %lu us, paper on %s (off %u, after %u), therm off %u.%u on %u.%u after %u.%u%s",
                     runs, (unsigned long)ms_now(), (unsigned long)ticks_us(w->t_off - w->t_on), paper, w->paper_off, w->paper_after, off.mean10 / 10u, off.mean10 % 10u,
                     on.mean10 / 10u, on.mean10 % 10u, after.mean10 / 10u, after.mean10 % 10u, w->capped ? " CAPPED" : "");
        else snprintf(run_lines[runs - 1u], sizeof run_lines[0], "run %u at %lu ms: REFUSED (%s)", runs, (unsigned long)ms_now(), w->why);
    }
    if (w->ran) {
        screen_line(5, "RUN %u: PB6 ON %lu US", runs, (unsigned long)ticks_us(w->t_off - w->t_on));
        screen_line(6, "PAPER ON %s", paper);
        screen_line(7, "%s (OFF %u AFTER %u)", ones == w->reads_on ? "1=NO PAPER" : ones == 0 ? "0=PAPER" : "MIXED", w->paper_off, w->paper_after);
        screen_line(8, "TH OFF %u..%u", off.lowest, off.highest);
        screen_line(9, "TH ON  %u..%u%s", on.lowest, on.highest, on.failed ? " ERR" : "");
        screen_line(10, "TH AFT %u..%u BAND %u", after.lowest, after.highest, pst_temperature_band((on.mean10 + 5u) / 10u));
    } else {
        screen_line(5, "RUN %u REFUSED, PB6 NOT ON", runs);
        screen_line(6, "BAD:%s%s%s", w->refused & PST_BAD_SUPPLY ? " PB6" : "", w->refused & PST_BAD_STROBE ? " PA9" : "", w->refused & PST_BAD_MOTOR ? " MOTOR PIN" : "");
        tint_v = 200; tint_u = 100;
    }
    screen_line(11, "NOW PB6 %u PA9 %u %s", (unsigned)pst_supply_high(), (unsigned)pst_strobe_reads_high(), (apx_spr_read(0x8040) >> 9) & 1u ? "IN?" : "OUT");
    screen_line(12, "DIFF %u, FIXED PINS %s", unexplained_after_run, forbidden_moved ? "MOVED" : "SAME");
    if (unexplained_after_run || forbidden_moved || pst_supply_high() || w->capped) { tint_v = 200; tint_u = 100; }
    screen_show();
    registers_page();
    results_page(w->ran ? "ran" : "refused");
    printf("printer2: pages of %u and %u bytes (the SDK's log ring holds 4096: the results page, printed last, is whole)\n", page_length[1], page_length[0]);
    print_page(1);
    print_page(0);
}

int main(void) {
    pst_snapshot(&found);                               /* before anything else: reads only */
    if (!apx_uart_init(115200, 6, -1)) apx_uart_console_enable(1);
    printf("PRINTER2: main\n"); flush_uart();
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

    screen_line(0, "PRINTER2 %.14s", APX_BUILD_ID);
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
            screen_line(7, "PRINT WILL BE REFUSED");
            printf("printer2: not ready: %s\n", why);
            tint_v = 200; tint_u = 100;
        }
    }
    screen_line(13, "KEY: LOG PAGE");
    screen_line(14, "POWER 3S = OFF");
    screen_show();
    compare_states();
    registers_page();
    results_page(aborted ? "ABORT: PB6 reads high, nothing written, PRINT does nothing" : "waiting for PRINT held 1 s");
    print_page(1);
    print_page(0);

    uint32_t power_since = 0, print_since = 0, last_end = 0, last_state = 0;
    unsigned power_armed = 0, power_holding = 0, print_armed = 0, print_holding = 0, next_page = 1, said_wait = 0;
    for (;;) {
        poll();
        struct apx_buttons_info keys;
        apx_buttons_get_info(&keys);
        const int power = (keys.state & APX_BUTTON_POWER) != 0, print = (keys.state & APX_BUTTON_PRINT) != 0;
        if (!power) { power_armed = 1; power_holding = 0; }
        else if (power_armed) {
            if (!power_holding) { power_holding = 1; power_since = ms_now(); }
            else if (ms_now() - power_since >= POWER_OFF_MS) {
                printf("power off requested\n");
                (void)apx_power_off();
                power_holding = 0; power_armed = 0;
            }
        }
        /* PRINT held 1 s, released since the last run, 5 s after it ended */
        if (!print) { print_armed = 1; print_holding = 0; said_wait = 0; }
        else if (print_armed && !aborted) {
            if (!print_holding) { print_holding = 1; print_since = ms_now(); }
            else if (ms_now() - print_since >= HOLD_MS) {
                if (runs && ms_now() - last_end < REPEAT_MS) {
                    if (!said_wait) { printf("printer2: PRINT ignored, the last run ended %lu ms ago (5000 needed); release and hold again\n", (unsigned long)(ms_now() - last_end)); said_wait = 1; }
                    print_armed = 0;
                } else {
                    print_armed = 0; print_holding = 0;
                    run_once();
                    last_end = ms_now();
                }
            }
        }
        const uint32_t others = keys.state & ~(uint32_t)(APX_BUTTON_POWER | APX_BUTTON_PRINT);
        if (others && !(last_state & ~(uint32_t)(APX_BUTTON_POWER | APX_BUTTON_PRINT))) {
            printf("---- printer2, page %u of 2, repeated ----\n", next_page + 1u);
            print_page(next_page);
            next_page ^= 1u;
        }
        last_state = keys.state;
    }
}
