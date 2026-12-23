/* photo-print: the camera's own job for one photo, on the Vision Print Camera 211646. RAM image, loaded like the DOOM build.
 *
 *   1. as printer4: record the printer pins as found; stop for good if the head supply PB6 reads high (PA9 driven low, nothing else on the
 *      printer or sensor side written, no key works); otherwise PA9 low and the printer conditions checked (pst_check);
 *   2. as preview: the front sensor (index 0) started in the order of the stock sensor switch 0x02049570, its 320 x 240 picture on the
 *      screen, every frame started at the panel's tearing-effect event;
 *   3. SHUTTER: one 640 x 480 frame from the same sensor (the capture block's scaler set to the full size, the second complete frame
 *      kept), capture stopped (stock 0x0202feb0(0)), turned into the stock print buffer (photo.c: 512 x 384 grey, stock contrast stretch),
 *      and that buffer shown on the screen (scaled to 320 x 240): what is shown is what will be printed;
 *   4. PRINT held 1 s (on a photo): the buffer through printer4's copy of the stock print path, 512 lines, then the stock 80-line feed;
 *      the photo stays on the screen; BACK: back to the live picture; DOWN held 1 s: feed 160 lines (printer3); 5 s between jobs;
 *   5. report on the screen, the USB log (tools/apxd.py logs) and the UART: UP prints the three log pages again, M a status line; POWER
 *      held 3 s powers off.
 *
 * This file has no register write (check_disasm.py checks that). Printer: printer_stock.c. Sensor: sensor_stock.c. Capture block:
 * capture_stock.c. Picture arithmetic: photo.c.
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
#include "sensor_stock.h"
#include "capture_stock.h"
#include "photo.h"

#define POWER_OFF_MS 3000u
#define HOLD_MS 1000u
#define REPEAT_MS 5000u
#define MAX_RUNS 16u
#define TICKS_PER_S 32768u
#define FRAME_TIMEOUT_TICKS TICKS_PER_S              /* SDK: camera.c gives a frame one second */
#define PHOTO_TIMEOUT_TICKS (3u * TICKS_PER_S / 2u)  /* per frame of the photo: 80 ms frames in a dim room, plus the latch */
#define AUTO_RESTARTS 2u

/* ------------------------------------------------------------------ buffers
 * EXTRA_RAM (photo-print.ld): the preview's two 320 x 240 NV21 capture destinations, the message/photo screen, the 240 x 320 frame sent
 * to the panel, and the 512 x 384 print buffer. LOW_RAM (the SDK's .large_buffer window): the 640 x 480 NV21 photo capture. */
#define W 320u
#define H 240u
#define PITCH 320u
#define FRAME_BYTES (PITCH * H * 3u / 2u)
static uint8_t frame[2][FRAME_BYTES] __attribute__((section(".screen_buffer"), aligned(32)));
static uint8_t text_frame[FRAME_BYTES] __attribute__((section(".screen_buffer"), aligned(32)));
#define PANEL_W 240u
#define PANEL_H 320u
#define PANEL_PITCH 256u
static uint8_t panel_frame[PANEL_PITCH * PANEL_H * 3u / 2u] __attribute__((section(".screen_buffer"), aligned(32)));
#define PHOTO_BYTES (PHOTO_CAPTURE_PITCH * PHOTO_CAPTURE_H * 3u / 2u)
uint8_t photo_frame[PHOTO_BYTES] __attribute__((section(".large_buffer"), aligned(32)));
uint8_t print_buffer[PST_DOTS * PHOTO_PRINT_W] __attribute__((section(".screen_buffer"), aligned(32)));
_Static_assert(PHOTO_PRINT_H == PST_DOTS && PHOTO_PRINT_W <= PST_PRINT_LINES_MAX, "the photo is the stock print size");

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
static uint32_t ticks_ms(uint32_t ticks) { return (uint32_t)(((uint64_t)ticks * 1000u + 16384u) / 32768u); }

/* ------------------------------------------------------------------ report: three pages kept in RAM (the SDK's log ring holds 4096 bytes)
 * 0 = printer results, 1 = printer registers, 2 = camera (sensor start, capture, photos). Page 2 is also printed as it is written. */
#define PAGES 3u
static char page[PAGES][6000];
static unsigned page_length[PAGES], page_dropped[PAGES];
static void say_to(unsigned p, int echo, const char *format, va_list args) {
    char line[240];
    int n = vsnprintf(line, sizeof line, format, args);
    if (n < 0) return;
    if ((unsigned)n >= sizeof line) n = sizeof line - 1;
    if (page_length[p] + (unsigned)n + 1 < sizeof page[p]) { memcpy(page[p] + page_length[p], line, (unsigned)n); page_length[p] += (unsigned)n; page[p][page_length[p]++] = '\n'; }
    else ++page_dropped[p];
    if (echo) { printf("%s\n", line); flush_uart(); }
}
static void say(unsigned p, const char *format, ...) __attribute__((format(printf, 2, 3)));
static void say(unsigned p, const char *format, ...) { va_list a; va_start(a, format); say_to(p, 0, format, a); va_end(a); }
static void cam(const char *format, ...) __attribute__((format(printf, 1, 2)));
static void cam(const char *format, ...) { va_list a; va_start(a, format); say_to(2, 1, format, a); va_end(a); }
static void print_page(unsigned p) {
    for (unsigned i = 0; i < page_length[p];) {
        unsigned n = 0;
        while (i + n < page_length[p] && page[p][i + n] != '\n') ++n;
        printf("%.*s\n", (int)n, page[p] + i);
        flush_uart();
        poll();
        i += n + 1;
    }
    if (page_dropped[p]) printf("(%u later lines of this page not kept)\n", page_dropped[p]);
}

/* ------------------------------------------------------------------ text (preview's) */
static const uint8_t font[59][5] = {
#include "font.inc"
};
static void draw_text(uint8_t *luma, unsigned x0, unsigned y0, const char *s, int shadow) {
    for (unsigned column = 0; s[column] && x0 + column * 12u + 12u <= W; ++column) {
        unsigned c = (unsigned char)s[column];
        if (c >= 'a' && c <= 'z') c -= 32;
        if (c < 0x20 || c > 0x5a) c = '?';
        const uint8_t *g = font[c - 0x20];
        for (unsigned pass = shadow ? 0 : 1; pass < 2; ++pass)
            for (unsigned x = 0; x < 5; ++x)
                for (unsigned y = 0; y < 7; ++y)
                    if (g[x] & (1u << y)) {
                        uint8_t *p = luma + (y0 + y * 2u + (pass ? 0u : 1u)) * PITCH + x0 + column * 12u + x * 2u + (pass ? 0u : 1u);
                        p[0] = p[1] = p[PITCH] = p[PITCH + 1] = pass ? 255 : 0;
                    }
    }
}

/* ------------------------------------------------------------------ the screen (preview's): picture point (x, y) is panel point (column y,
 * line 319 - x) when the camera is held normally (AGENTS.md); frames go out in the panel's own order (MADCTL 00), at its TE event. */
static uint32_t turn_ticks;
static void turn_to_panel(const uint8_t *planes) {
    const uint32_t from = apx_ticks();
    const uint8_t *vu = planes + PITCH * H;
    uint8_t *out_vu = panel_frame + PANEL_PITCH * PANEL_H;
    for (unsigned c0 = 0; c0 < PANEL_W; c0 += 16u)
        for (unsigned l0 = 0; l0 < PANEL_H; l0 += 32u)
            for (unsigned l = l0; l < l0 + 32u; ++l) {
                const uint8_t *in = planes + c0 * PITCH + (W - 1u - l);
                uint8_t *out = panel_frame + l * PANEL_PITCH + c0;
                for (unsigned c = 0; c < 16u; ++c, in += PITCH) out[c] = *in;
            }
    for (unsigned c0 = 0; c0 < PANEL_W / 2u; c0 += 8u)
        for (unsigned l0 = 0; l0 < PANEL_H / 2u; l0 += 32u)
            for (unsigned l = l0; l < l0 + 32u; ++l) {
                const uint8_t *in = vu + c0 * PITCH + (W / 2u - 1u - l) * 2u;
                uint8_t *out = out_vu + l * PANEL_PITCH + c0 * 2u;
                for (unsigned c = 0; c < 8u; ++c, in += PITCH) { out[c * 2u] = in[0]; out[c * 2u + 1u] = in[1]; }
            }
    turn_ticks = apx_ticks() - from;
}
static const uint8_t *shown;
static void display_release(void) { if (shown && apx_display_status() != APX_DISPLAY_BUSY) shown = NULL; }
static int display_send(const uint8_t *planes) {
    if (apx_display_status() != APX_DISPLAY_READY) return -1;
    turn_to_panel(planes);
    if (apx_display_blit_nv21(0, 0, PANEL_W, PANEL_H, panel_frame, panel_frame + PANEL_PITCH * PANEL_H, PANEL_PITCH)) return -1;
    shown = panel_frame;
    return 0;
}
static void display_idle(void) {
    for (uint32_t end = apx_ticks() + TICKS_PER_S / 2u; apx_display_status() == APX_DISPLAY_BUSY && !apx_deadline_expired(end);) poll();
    display_release();
}

#define COLS 26u
#define ROWS 15u
static char text[ROWS][COLS + 1];
static uint8_t tint_v = 128, tint_u = 128;
static void screen_line(unsigned row, const char *format, ...) __attribute__((format(printf, 2, 3)));
static void screen_line(unsigned row, const char *format, ...) {
    if (row >= ROWS) return;
    va_list args; va_start(args, format);
    vsnprintf(text[row], sizeof text[row], format, args);
    va_end(args);
}
static void screen_clear(void) { memset(text, 0, sizeof text); tint_v = tint_u = 128; }
/* The message screen. */
static void screen_show(void) {
    display_idle();
    if (apx_display_status() != APX_DISPLAY_READY) return;
    memset(text_frame, 0x10, PITCH * H);
    for (unsigned i = 0; i < PITCH * H / 2u; i += 2) { text_frame[PITCH * H + i] = tint_v; text_frame[PITCH * H + i + 1] = tint_u; }
    for (unsigned row = 0; row < ROWS; ++row) draw_text(text_frame, 4, row * 16u + 1u, text[row], 0);
    (void)display_send(text_frame);
    display_idle();
}
/* The print buffer on the screen, with up to two lines of text (top and bottom, shadowed) drawn over the copy sent to the screen only. */
static void photo_show(const char *top, const char *bottom) {
    display_idle();
    if (apx_display_status() != APX_DISPLAY_READY) return;
    photo_to_screen(print_buffer, text_frame, W, H, PITCH);
    if (top) draw_text(text_frame, 4, 2, top, 1);
    if (bottom) draw_text(text_frame, 4, H - 18u, bottom, 1);
    (void)display_send(text_frame);
    display_idle();
}

/* ------------------------------------------------------------------ the printer side (printer4's) */
static struct pst_snapshot found, started, ready, leaving;
static struct pst_job last;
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
static const char *phase_text(unsigned p, char *buffer) {
    buffer[0] = (char)('0' + (p & 1u)); buffer[1] = (char)('0' + ((p >> 1) & 1u)); buffer[2] = (char)('0' + ((p >> 2) & 1u)); buffer[3] = (char)('0' + ((p >> 3) & 1u));
    buffer[4] = 0;
    return buffer;
}
static unsigned phases_of(const struct pst_snapshot *s) {
    return (s->pins[K_LEVEL][2] & 1u) | (((s->pins[K_LEVEL][3] >> 10) & 1u) << 1) | (((s->pins[K_LEVEL][0] >> 3) & 1u) << 2) | (((s->pins[K_LEVEL][3] >> 11) & 1u) << 3);
}
static unsigned long units_us(uint32_t units) { return (unsigned long)((units * 5u + 1u) / 3u); }

static void registers_page(void) {
    static const char bank_letter[PST_BANKS] = {'A', 'B', 'D', 'E'};
    page_length[1] = 0;
    const int have = runs > 0, inside = have && last.supply_raised;
    say(1, "photo-print build %s: registers (page 2 of 3). Columns: found / after SDK start-up%s", APX_BUILD_ID,
        inside ? " / before press / end of motion (PB6 on) / after press" : have ? " / before press / after press (refused: PB6 not raised)" : "");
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

/* Differences between before and after the latest press, and between "ready" (after the first sensor start, before any press) and now on
 * the printer pins that must end as they were: PA3 PA6; PB0 PB1 PB5 PB6; PD0 PD13 PD15; PE10 PE11 PE15. */
static unsigned unexplained_after_run, forbidden_moved;
static void compare_states(void) {
    unexplained_after_run = forbidden_moved = 0;
    pst_snapshot(&leaving);
    for (unsigned k = 0; k < PST_KINDS; ++k)
        for (unsigned b = 0; b < PST_BANKS; ++b) {
            const uint32_t meant = b == 0 ? (k == K_LEVEL ? 0x00c0u : 0u) : b == 3 ? 0x001eu : 0u;
            if (runs && ((last.before.pins[k][b] ^ last.after.pins[k][b]) & ~meant)) ++unexplained_after_run;
            const uint32_t keep = b == 0 ? 0x0048u : b == 1 ? 0x0063u : b == 2 ? 0xa001u : 0x8c00u;
            if ((ready.pins[k][b] ^ leaving.pins[k][b]) & keep) ++forbidden_moved;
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
    case PST_REFUSED_NO_PAPER: return "NO PAPER"; case PST_REFUSED_HOT: return "TOO HOT";
    case PST_REFUSED_THERM: return "THERMISTOR?"; case PST_REFUSED_BUFFER: return "TOO DARK";
    case PST_STOPPED_HOT: return "STOPPED: HOT"; case PST_STOPPED_THERM: return "STOPPED: THERM";
    case PST_STOPPED_BUDGET: return "STOPPED: BUDGET"; case PST_STOPPED_STROBE: return "STOPPED: STROBE";
    default: return "REFUSED: PINS";
    }
}

static void results_page(const char *state) {
    const struct pst_pin *strobe = &pst_pins[1], *supply = &pst_pins[0], *latch = &pst_pins[2];
    char p4[5], p4b[5];
    page_length[0] = 0;
    say(0, "photo-print build %s: results (page 1 of 3; UP prints all three pages again)", APX_BUILD_ID);
    say(0, "state: %s", state);
    say(0, "limits: pulse <= %u units (%lu us at 1.667 us/unit), <= %u units per line; print cap %u ms, feed cap %u ms, PB6 on <= %u ms; thermistor stop at band 8 (as stock refuses), "
        "a failed read, <= %u or >= %u; picture refused over %u%% of dot-passes heated; watchdog selector %u manual while PB6 is on",
        PST_STROBE_UNITS_MAX, units_us(PST_STROBE_UNITS_MAX), PST_LINE_UNITS_MAX, PST_PRINT_CAP_MS, PST_MOTION_CAP_MS, PST_SUPPLY_CAP_MS,
        PST_THERM_SHORT, PST_THERM_OPEN, PST_HEAT_PERCENT_MAX, PST_WINDOW_WATCHDOG);
    say(0, "found: PB6 %u %s; PA9 %u %s (now %u); PB5 latch %u %s; phases %s", bit_of(&found, K_LEVEL, supply), bit_of(&found, K_DIR, supply) ? "INPUT" : "output",
        bit_of(&found, K_LEVEL, strobe), bit_of(&found, K_DIR, strobe) ? "input" : "output", (unsigned)pst_strobe_reads_high(),
        bit_of(&found, K_LEVEL, latch), bit_of(&found, K_DIR, latch) ? "INPUT" : "output", phase_text(phases_of(&found), p4));
    for (unsigned i = 0; i < runs && i < MAX_RUNS; ++i) say(0, "%s", run_lines[i]);
    if (runs) {
        const struct pst_job *j = &last;
        say(0, "latest press (%u): %s, outcome: %s", runs, j->print ? "PRINT" : "FEED", pst_outcome_name[j->outcome]);
        if (j->print) say(0, "  picture: %u lines x %u dots, %u dark pixels, %u dot-passes heated = %u%% (limit %u%%)", j->buffer_info.lines, PST_DOTS, j->buffer_info.dark,
                          j->buffer_info.heated, j->buffer_info.heated_percent, PST_HEAT_PERCENT_MAX);
        if (j->outcome == PST_REFUSED_PINS || j->outcome == PST_REFUSED_BUFFER) say(0, "  REFUSED before PB6: %s. Nothing was raised or moved.", j->why);
        if (j->supply_raised) {
            say(0, "  PB6 on for %lu us; paper PA7 (0 = paper): supply off %u, after the stock settle %u, end of motion %u, after PB6 low %u",
                (unsigned long)ticks_us(j->t_off - j->t_on), j->paper_off, j->paper_on, j->paper_end, j->paper_after);
            if (!j->paper_on) say(0, "  thermistor at the job's start (stock 0x0204af68): %s%u, band %u", j->therm_on_err ? "ERROR " : "", j->therm_on, j->band_on);
            if (j->print && !j->paper_on && j->outcome != PST_REFUSED_HOT && j->outcome != PST_REFUSED_THERM) {
                say(0, "  print: %u/%u lines in %lu us (%lu us per line), %u half-steps (print flag %u first), %u half-line paper checks",
                    j->lines_printed, j->lines_asked, (unsigned long)ticks_us(j->t_print_end - j->t_print_start),
                    (unsigned long)(j->lines_printed ? ticks_us(j->t_print_end - j->t_print_start) / j->lines_printed : 0u), j->half_steps_print, j->print_flag_first,
                    j->paper_halflines_checked);
                say(0, "  strobes: %u pulses (%u passes per line), %lu units = %lu us total on the camera; max pulse %lu units = %lu us; max per line %lu units = %lu us; "
                    "%lu dot-strobes; base count %u (band %u at the print's start, thermistor %u)",
                    j->strobes, 2u * PST_PASSES, (unsigned long)j->strobe_units, units_us(j->strobe_units), (unsigned long)j->strobe_units_max, units_us(j->strobe_units_max),
                    (unsigned long)j->line_units_max, units_us(j->line_units_max), (unsigned long)j->dot_strobes, j->base_count, j->band_print, j->therm_print);
                say(0, "  thermistor after each line: %u reads, min %u max %u last %u%s", j->therm_line_reads, j->therm_line_min, j->therm_line_max, j->therm_line_last,
                    j->strobes_refused ? "; STROBE HELPER REFUSED (PB6 low or PA9 not an output)" : "");
                char line[200]; unsigned n = (unsigned)snprintf(line, sizeof line, "  thermistor at the print's start and after every 32 lines:");
                for (unsigned i = 0; i < PST_THERM_TRACE && n < sizeof line; ++i) if (j->therm_trace[i]) n += (unsigned)snprintf(line + n, sizeof line - n, " %u", j->therm_trace[i]);
                say(0, "%s", line);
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
        say(0, "  after the press against before it: %u unexplained register differences; printer pins that must end as they were after start-up: %s",
            unexplained_after_run, forbidden_moved ? "CHANGED" : "unchanged");
    }
    say(0, "since launch: %u lines printed, %u fed. PB6 now %u, PA9 now %u, phases now %s. SHUTTER: photo; M while live: other sensor; PRINT held 1 s on a photo: print %u lines + feed %u; "
        "BACK: live picture; DOWN held 1 s: feed %u; POWER held 3 s: off.", total_printed, total_fed, (unsigned)pst_supply_high(), (unsigned)pst_strobe_reads_high(),
        phase_text(pst_phases_now(), p4), PHOTO_PRINT_W, PST_POST_FEED_LINES, PST_FEED_LONG_LINES);
}

/* ------------------------------------------------------------------ the camera side (preview's, with the photo) */
enum { IDLE, RUNNING, FAILED, ABORTED, FROZEN };
static unsigned state = IDLE, sensor_index, restarts, photos, photo_ok;
static int armed = -1, pending = -1;
static uint32_t armed_since, started_at, frames, frames_total, late_arms, capture_errors, last_error_status;
static uint32_t fps_window_start, fps_window_frames, fps_tenths;
static unsigned photo_lo, photo_hi;
static struct pst_buffer_info photo_info;
static const char *const result_names[4] = {"ack", "NACK", "TIMEOUT", "-"};

static void frame_prepare(unsigned n) { (void)apx_dma_clean(frame[n], FRAME_BYTES); (void)apx_dma_invalidate(frame[n], FRAME_BYTES); }
static int frame_free(unsigned n) { return pending != (int)n; }
/* The first two steps of the stock sensor switch (0x02049590, 0x0204959c -> 0x02033d84), and what the stock print path does before a
 * print from the capture screen (0x0200980c: 0x0202feb0(0), capture off). */
static void capture_stop(void) {
    cap_gate_on();
    cap_disable();
    cap_scaled_off();
    armed = pending = -1;
}
static int capture_clocked(void) { return !(apx_spr_read(0x8840) & 0x08000000u); }
static void log_capture_registers(const char *when) {
    uint32_t v[CAP_REGS];
    if (!capture_clocked()) { cam("%s: capture block clock gate is off (8840=%08lx): its registers are not read", when, (unsigned long)apx_spr_read(0x8840)); return; }
    cap_snapshot(v);
    cam("%s: b000=%08lx b004=%08lx b008=%08lx b00c=%08lx b014=%08lx b018=%08lx b01c=%08lx b030=%08lx b034=%08lx", when, (unsigned long)v[0], (unsigned long)v[1],
        (unsigned long)v[2], (unsigned long)v[3], (unsigned long)v[4], (unsigned long)v[5], (unsigned long)v[6], (unsigned long)v[7], (unsigned long)v[8]);
    cam("%s: b060=%08lx b064=%08lx b068=%lx b180=%08lx b184=%08lx b188=%08lx 8840=%08lx 4800=%08lx", when, (unsigned long)v[9], (unsigned long)v[10],
        (unsigned long)v[11], (unsigned long)v[12], (unsigned long)v[13], (unsigned long)v[14], (unsigned long)v[15], (unsigned long)v[16]);
}
static void fail(const char *line1, const char *line2) {
    capture_stop();
    state = FAILED;
    cam("S%u FAILED: %s %s. SHUTTER tries again.", sensor_index, line1, line2);
    screen_clear();
    screen_line(0, "PRINTER5 %.16s", APX_BUILD_ID);
    screen_line(2, "SENSOR %u: NO PICTURE", sensor_index);
    screen_line(4, "%s", line1);
    screen_line(5, "%s", line2);
    screen_line(8, "SHUTTER: AGAIN  M: OTHER");
    screen_line(9, "DOWN 1S: FEED PAPER");
    screen_line(10, "POWER 3S: OFF");
    tint_v = 200; tint_u = 100;
    screen_show();
}

/* preview's sensor_start, unchanged but for the messages: the stock sensor switch 0x02049570 for one sensor. */
static void sensor_start(unsigned index) {
    struct stk_phase first_stop;
    struct stk_id_read reads[STK_PROFILES];
    uint32_t sensor_after[STK_REGS];
    unsigned probed = 0, table_result = STK_SKIPPED, table_pairs = 0, orientation = STK_SKIPPED, effect = STK_SKIPPED;
    int match = -1, latched = -1;

    sensor_index = index;
    if (stk_printer_supply_high()) {
        state = ABORTED;
        cam("ABORT: PB6 (print head supply) reads high. Nothing on the sensor or capture side is written.");
        screen_clear();
        screen_line(0, "PRINTER5 %.16s", APX_BUILD_ID);
        screen_line(3, "ABORT: PB6 HIGH");
        screen_line(4, "SENSORS NOT TOUCHED");
        tint_v = 200; tint_u = 100;
        screen_show();
        return;
    }
    cam("S%u: start (stock switch 0x02049570, select 0x0204%s)", index, index ? "90a0" : "9110");
    capture_stop();                                           /* 0x02049590, 0x0204959c */
    stk_select(index);                                        /* 0x020495c4 -> 0x02049558 -> 0x02049048 */
    stk_bus_setup(&first_stop);                               /*   0x0204917c..0x0204919c */
    for (; probed < STK_PROFILES && match < 0; ++probed) {    /*   0x02049230..0x020493b4 */
        const struct stk_id_read *r = &reads[probed];
        stk_id_read(&stk_profiles[probed], &reads[probed]);
        if (r->address_w.result == STK_ACK && r->address_r.result == STK_ACK && r->data.result != STK_TIMEOUT && r->data.result != STK_SKIPPED &&
            r->value == stk_profiles[probed].id) match = (int)probed;
    }
    if (match >= 0 && stk_profiles[match].id == 0x39) {
        table_pairs = stk_program_id39(&table_result);        /*   0x020493f4..0x020494bc */
        if (table_result == STK_ACK) {
            stk_mclk_id39();                                  /* 0x020495d8 */
            stk_dvp_pins();                                   /* 0x020495f0 */
            cap_dvp_setup_id39();                             /*   0x0203a528, 0x020495f4 */
            frame_prepare(0); frame_prepare(1);
            latched = cap_scaled_start(frame[0], frame[0] + PITCH * H, W, H, PITCH);   /* 0x02049614: 0x02033f40 */
            orientation = stk_orientation_id39(index);        /* 0x0204962c */
            apx_delay_ms(400);                                /* 0x02049634 */
            cap_enable();                                     /* 0x0204963c */
            cap_disable();                                    /* 0x02049644 -> 0x02047e90 */
            effect = stk_effect_none_id39();                  /*   0x02048cd4..0x02048d44, 0x02048f94 */
            cap_enable();                                     /*   0x02048fa4 */
            armed = 0; armed_since = started_at = apx_ticks();
        }
    }
    stk_snapshot(sensor_after);
    cam("S%u: first STOP %s st=%02x; 8868=%08lx 8348=%08lx 884c=%08lx 9090=%lx 800c=%04lx 804c=%04lx", index, result_names[first_stop.result & 3u], first_stop.status,
        (unsigned long)sensor_after[0], (unsigned long)sensor_after[1], (unsigned long)sensor_after[4], (unsigned long)sensor_after[5],
        (unsigned long)sensor_after[10], (unsigned long)sensor_after[11]);
    for (unsigned n = 0; n < probed; ++n) {
        const struct stk_profile *p = &stk_profiles[n];
        const struct stk_id_read *r = &reads[n];
        cam("S%u id %02x @%02x reg %02x: addrW %s reg %s addrR %s data %s(%02x) -> read %02x%s", index, p->id, p->write_address, p->id_register,
            result_names[r->address_w.result & 3u], result_names[r->reg.result & 3u], result_names[r->address_r.result & 3u], result_names[r->data.result & 3u],
            r->data.status, r->value, (int)n == match ? " MATCH" : "");
    }
    if (match < 0) {
        int any_timeout = 0;
        for (unsigned n = 0; n < probed; ++n) any_timeout |= reads[n].address_w.result == STK_TIMEOUT;
        fail("NO SENSOR ANSWERS", any_timeout ? "(I2C TIMEOUTS)" : "(NO ID MATCH)");
        return;
    }
    if (stk_profiles[match].id != 0x39) {
        char id[24]; snprintf(id, sizeof id, "ID %02X ANSWERED", stk_profiles[match].id);
        fail(id, "ONLY ID 39 IS DRIVEN");
        return;
    }
    cam("S%u: table %u of %u pairs, last %s; latch %s; orientation %s; effect %s", index, table_pairs, stk_id39_pairs(), result_names[table_result & 3u],
        latched < 0 ? "-" : latched ? "cleared" : "still set after 60 ms (as expected with capture off)", result_names[orientation & 3u], result_names[effect & 3u]);
    if (table_result != STK_ACK) {
        char where[24]; snprintf(where, sizeof where, "AT PAIR %u: %s", table_pairs, result_names[table_result & 3u]);
        fail("REGISTER TABLE STOPPED", where);
        return;
    }
    if (orientation != STK_ACK || effect != STK_ACK) cam("S%u: WARNING: a register write after the table was not acknowledged; going on", index);
    log_capture_registers("capture on");
    state = RUNNING;
    frames = 0; fps_window_start = apx_ticks(); fps_window_frames = 0; fps_tenths = 0;
}

/* Back to the live picture without touching the sensor (it has kept streaming): the capture block set to 320 x 240 again and armed, as
 * the stock preview start 0x02033f40 does. If no frame comes within 1 s, preview_poll restarts the sensor (as in preview). */
static void live_resume(void) {
    if (state == ABORTED) return;
    if (stk_printer_supply_high()) { cam("live: PB6 reads high, capture not restarted"); return; }
    capture_stop();
    frame_prepare(0); frame_prepare(1);
    const int latched = cap_scaled_start(frame[0], frame[0] + PITCH * H, W, H, PITCH);
    cap_enable();
    armed = 0; armed_since = started_at = apx_ticks();
    state = RUNNING; restarts = 0;
    frames = 0; fps_window_start = apx_ticks(); fps_window_frames = 0; fps_tenths = 0;
    cam("live: capture back at %ux%u (latch %s)", W, H, latched ? "cleared" : "still set (capture was off)");
}

static void preview_poll(void) {
    if (state != RUNNING) return;
    display_release();
    if (armed >= 0) {
        const uint32_t status = cap_status();
        if (status & CAP_STATUS_ERRORS) {
            ++capture_errors; last_error_status = status;
            cap_recover(status);
            cap_ack(status & CAP_STATUS_ERRORS);
            if (capture_errors <= 4) printf("S%u: capture error event, b00c=%08lx\n", sensor_index, (unsigned long)status);
        }
        if ((status & CAP_STATUS_SCALED_DONE) && !cap_armed()) {
            const unsigned done = (unsigned)armed, other = done ^ 1u;
            cap_ack(status & ~CAP_STATUS_ERRORS);
            if (frame_free(other)) { cap_rearm(frame[other], frame[other] + PITCH * H); armed = (int)other; armed_since = apx_ticks(); }
            else { armed = -1; ++late_arms; }
            (void)apx_dma_invalidate(frame[done], FRAME_BYTES);
            ++frames; ++frames_total; ++fps_window_frames;
            if (frames == 1) printf("S%u: first frame, %lu ms after capture on\n", sensor_index, (unsigned long)ticks_ms(apx_ticks() - started_at));
            char line[64];
            snprintf(line, sizeof line, "S%u SHUTTER: PHOTO M: SWAP %lu.%lu%s", sensor_index, (unsigned long)(fps_tenths / 10u), (unsigned long)(fps_tenths % 10u), capture_errors ? " ERR" : "");
            draw_text(frame[done], 4, 2, line, 1);
            pending = (int)done;
        }
    }
    if (pending >= 0 && !shown && !display_send(frame[pending])) { frame_prepare((unsigned)pending); pending = -1; }
    if (armed < 0) {
        for (unsigned n = 0; n < 2 && armed < 0; ++n)
            if (frame_free(n)) { cap_rearm(frame[n], frame[n] + PITCH * H); armed = (int)n; armed_since = apx_ticks(); }
    }
    const uint32_t now = apx_ticks();
    if (now - fps_window_start >= TICKS_PER_S) {
        fps_tenths = (uint32_t)((uint64_t)fps_window_frames * 10u * TICKS_PER_S / (now - fps_window_start));
        fps_window_start = now; fps_window_frames = 0;
    }
    if (armed >= 0 && now - armed_since >= FRAME_TIMEOUT_TICKS) {
        if (restarts < AUTO_RESTARTS) cam("S%u: NO FRAME for 1 s after %lu frames (automatic restart %u of %u)", sensor_index, (unsigned long)frames, restarts + 1u, AUTO_RESTARTS);
        else cam("S%u: NO FRAME for 1 s after %lu frames, %u restarts used: giving up", sensor_index, (unsigned long)frames, AUTO_RESTARTS);
        log_capture_registers("no frame");
        if (restarts < AUTO_RESTARTS) {
            /* NOT STOCK (preview's): page 0 first, with the pair the table itself contains (fd 00), on the sensor that has answered ID 39. */
            ++restarts;
            if (!stk_printer_supply_high()) cam("S%u: page 0 before the restart: %s", sensor_index, result_names[stk_reg_write(0x42, 0xfd, 0x00) & 3u]);
            sensor_start(sensor_index);
        } else {
            char values[COLS + 1]; snprintf(values, sizeof values, "B00C=%08lX", (unsigned long)cap_status());
            fail("SENSOR SENDS NO FRAMES", values);
        }
    }
}

/* One complete scaled frame into the photo buffer: wait for the event and the hardware's clearing of the one-shot enable (SDK camera.c
 * apx_camera_poll), errors handled as preview_poll does. 0 on success. */
static int photo_wait_frame(uint32_t *took) {
    const uint32_t from = apx_ticks();
    for (uint32_t end = from + PHOTO_TIMEOUT_TICKS; !apx_deadline_expired(end);) {
        poll();
        const uint32_t status = cap_status();
        if (status & CAP_STATUS_ERRORS) { ++capture_errors; last_error_status = status; cap_recover(status); cap_ack(status & CAP_STATUS_ERRORS); }
        if ((status & CAP_STATUS_SCALED_DONE) && !cap_armed()) { cap_ack(status & ~CAP_STATUS_ERRORS); *took = apx_ticks() - from; return 0; }
    }
    return -1;
}
/* SHUTTER: the capture block's scaler set to the full 640 x 480 (stock 0x02033f40's formulas with output = window: factor 1), two
 * frames, the second kept (the first may follow the size change), capture off; then the print buffer. */
static void take_photo(void) {
    ++photos;
    screen_clear();
    display_idle();
    capture_stop();
    (void)apx_dma_clean(photo_frame, PHOTO_BYTES); (void)apx_dma_invalidate(photo_frame, PHOTO_BYTES);
    const int latched = cap_scaled_start(photo_frame, photo_frame + PHOTO_CAPTURE_PITCH * PHOTO_CAPTURE_H, PHOTO_CAPTURE_W, PHOTO_CAPTURE_H, PHOTO_CAPTURE_PITCH);
    cap_enable();
    uint32_t took[2] = {0, 0};
    int ok = !photo_wait_frame(&took[0]);
    if (ok) { cap_rearm(photo_frame, photo_frame + PHOTO_CAPTURE_PITCH * PHOTO_CAPTURE_H); ok = !photo_wait_frame(&took[1]); }
    capture_stop();                                           /* stock 0x0202feb0(0): nothing writes into RAM from here on */
    (void)apx_dma_invalidate(photo_frame, PHOTO_BYTES);
    if (!ok) {
        cam("photo %u: NO FRAME (latch %s, first frame %s); b00c=%08lx", photos, latched ? "cleared" : "set", took[0] ? "came" : "did not come", (unsigned long)cap_status());
        photo_ok = 0;
        live_resume();
        return;
    }
    const uint32_t t0 = apx_ticks();
    photo_make_print_buffer(photo_frame, print_buffer, &photo_lo, &photo_hi);
    const uint32_t t1 = apx_ticks();
    pst_buffer_figures(print_buffer, PHOTO_PRINT_W, &photo_info);
    unsigned long sum = 0; for (unsigned i = 0; i < PHOTO_CAPTURE_W * PHOTO_CAPTURE_H; ++i) sum += photo_frame[i];
    cam("photo %u: frames after %lu and %lu ms; capture luma mean %lu; print buffer %ux%u made in %lu ms, stretch bounds %u..%u; %u dark pixels, "
        "%u%% of dot-passes heated (limit %u%%)%s", photos, (unsigned long)ticks_ms(took[0]), (unsigned long)ticks_ms(took[1]), sum / (PHOTO_CAPTURE_W * PHOTO_CAPTURE_H),
        PHOTO_PRINT_W, PHOTO_PRINT_H, (unsigned long)ticks_ms(t1 - t0), photo_lo, photo_hi, photo_info.dark, photo_info.heated_percent, PST_HEAT_PERCENT_MAX,
        photo_info.ok ? "" : ": TOO DARK, PRINT WILL BE REFUSED");
    photo_ok = 1;
    state = FROZEN;
    photo_show(photo_info.ok ? "PRINT 1S: PRINT" : "TOO DARK TO PRINT", "BACK: LIVE");
}

/* ------------------------------------------------------------------ one job (printer4's run_once) */
static void run_once(unsigned print, const char *key) {
    const unsigned was = state;
    if (print) photo_show("PRINTING...", "WAIT, KEYS OFF");
    else {
        if (was == RUNNING) capture_stop();               /* the feed does not need the capture; stopped for the length of the job */
        screen_clear();
        screen_line(5, "FEEDING %u LINES...", PST_FEED_LONG_LINES);
        screen_show();
    }
    display_idle();                                       /* no screen transfer during the job */
    if (print) capture_stop();                            /* already off since the photo (stock 0x0200980c); belt and braces */
    printf("photo-print: press %u (%s): %s now; UART silent until it ends\n", runs + 1u, key, print ? "photo print" : "feed");
    flush_uart();
    pst_job(&last, print ? print_buffer : 0, PHOTO_PRINT_W, print ? PST_POST_FEED_LINES : PST_FEED_LONG_LINES);
    ++runs;
    total_printed += last.lines_printed;
    total_fed += last.lines_fed;
    compare_states();
    const struct pst_job *j = &last;
    const struct stats before = stats_of(j->therm_before, j->therm_before_err, PST_READS_OFF), after = stats_of(j->therm_after, j->therm_after_err, PST_READS_OFF);
    if (runs <= MAX_RUNS)
        snprintf(run_lines[runs - 1u], sizeof run_lines[0], "press %u at %lu ms, %s: %s; printed %u/%u, fed %u/%u; %u strobes, %lu us, max %lu us; PB6 on %lu us; paper off %u on %u end %u; therm %u.%u -> %u.%u, on %u, lines %u..%u",
                 runs, (unsigned long)ms_now(), key, pst_outcome_name[j->outcome], j->lines_printed, j->lines_asked, j->lines_fed, j->asked_feed, j->strobes, units_us(j->strobe_units),
                 units_us(j->strobe_units_max), (unsigned long)(j->supply_raised ? ticks_us(j->t_off - j->t_on) : 0u), j->paper_off, j->paper_on, j->paper_end,
                 before.mean10 / 10u, before.mean10 % 10u, after.mean10 / 10u, after.mean10 % 10u, j->therm_on, j->therm_line_min, j->therm_line_max);
    registers_page();
    results_page(j->outcome == PST_DONE ? "done" : pst_outcome_name[j->outcome]);
    char top[COLS + 1], bottom[COLS + 1];
    snprintf(top, sizeof top, "%u: %s %u/%u", runs, short_outcome(j->outcome), print ? j->lines_printed : j->lines_fed, print ? j->lines_asked : j->asked_feed);
    const int odd = j->outcome != PST_DONE || unexplained_after_run || forbidden_moved || pst_supply_high() || pst_phases_now() || pst_strobe_reads_high();
    snprintf(bottom, sizeof bottom, "%s", odd ? "SEE LOG. BACK: LIVE" : "BACK: LIVE");
    if (was == FROZEN) photo_show(top, bottom);
    else {
        char p4[5];
        screen_clear();
        screen_line(5, "%s", top);
        screen_line(7, "TH %u>%u ON %u", before.mean10 / 10u, after.mean10 / 10u, j->therm_on == 0xffff ? 0u : j->therm_on);
        screen_line(8, "NOW PB6 %u PA9 %u PH %s", (unsigned)pst_supply_high(), (unsigned)pst_strobe_reads_high(), phase_text(pst_phases_now(), p4));
        screen_line(9, "DIFF %u, FIXED PINS %s", unexplained_after_run, forbidden_moved ? "MOVED" : "SAME");
        if (odd) { tint_v = 200; tint_u = 100; }
        screen_show();
        wait_ms(1500);
        if (was == RUNNING) live_resume();
    }
    printf("photo-print: pages of %u and %u bytes\n", page_length[1], page_length[0]);
    print_page(1);
    print_page(0);
}

static void status_line(void) {
    struct apx_display_te_info te;
    apx_display_get_te_info(&te);
    printf("photo-print: state %u, sensor %u, %lu frames (%lu since start), %lu.%lu fps, %lu late re-arms, %lu capture errors (last %08lx); photos %u; TE %s, "
           "%lu synced, %lu without; PB6 %u PA9 %u\n", state, sensor_index, (unsigned long)frames, (unsigned long)frames_total, (unsigned long)(fps_tenths / 10u),
           (unsigned long)(fps_tenths % 10u), (unsigned long)late_arms, (unsigned long)capture_errors, (unsigned long)last_error_status, photos,
           te.enabled ? "on" : "OFF", (unsigned long)te.synced, (unsigned long)te.timeouts, (unsigned)pst_supply_high(), (unsigned)pst_strobe_reads_high());
}

int main(void) {
    pst_snapshot(&found);                               /* before anything else: reads only */
    if (!apx_uart_init(115200, 6, -1)) apx_uart_console_enable(1);
    printf("PRINTER5: main\n"); flush_uart();
    apx_usb_init();
    apx_buttons_init();
    apx_display_init();
    for (uint32_t end = apx_ticks() + 3u * TICKS_PER_S; apx_display_status() != APX_DISPLAY_READY;) {
        poll();
        if (apx_display_status() == APX_DISPLAY_ERROR) { printf("display init failed\n"); break; }
        if (apx_deadline_expired(end)) { printf("display init timed out\n"); break; }
    }
    const int rotation_set = apx_display_set_rotation(APX_DISPLAY_ROTATE_0), te_set = apx_display_set_te_sync(1);
    wait_ms(50);
    pst_snapshot(&started);
    cam("photo-print build %s: screen panel order %s, TE sync %s; photo capture at %08lx, print buffer at %08lx (%u x %u)", APX_BUILD_ID,
        rotation_set ? "NOT SET" : "set", te_set ? "NOT SET" : "on", (unsigned long)(uintptr_t)photo_frame, (unsigned long)(uintptr_t)print_buffer, PHOTO_PRINT_W, PHOTO_PRINT_H);

    const struct pst_pin *supply = &pst_pins[0];
    unsigned bad = 0;
    const char *why = "ok";
    if (pst_supply_high() || bit_of(&found, K_LEVEL, supply)) {
        aborted = 1;                                    /* nothing on the printer or sensor side is written but PA9 low */
        pst_strobe_low();
        state = ABORTED;
        screen_clear();
        screen_line(0, "PRINTER5 %.16s", APX_BUILD_ID);
        screen_line(2, "ABORT: PB6 HIGH");
        screen_line(3, "PA9 DRIVEN LOW, NO KEY WORKS");
        tint_v = 200; tint_u = 100;
        screen_show();
    } else {
        pst_strobe_low();
        pst_cold_setup();
        bad = pst_check(&why);
        if (bad) {
            screen_clear();
            screen_line(0, "PRINTER5 %.16s", APX_BUILD_ID);
            screen_line(2, "PRINTER NOT READY:");
            screen_line(3, "%s%s%s%s", bad & PST_BAD_SUPPLY ? " PB6" : "", bad & PST_BAD_STROBE ? " PA9" : "", bad & PST_BAD_MOTOR ? " MOTOR" : "", bad & PST_BAD_LATCH ? " PB5" : "");
            screen_line(4, "PRESSES WILL BE REFUSED");
            tint_v = 200; tint_u = 100;
            screen_show();
            printf("photo-print: printer not ready: %s\n", why);
            wait_ms(2000);
        }
        log_capture_registers("entry");                 /* reads only */
        restarts = 0;
        sensor_start(0);                                /* the front sensor (owner, 2026-12-20) */
    }
    pst_snapshot(&ready);
    compare_states();
    registers_page();
    results_page(aborted ? "ABORT: PB6 reads high; PA9 driven low, nothing else written, no key does anything" : bad ? "printer not ready: presses will be refused" :
                 "live picture: SHUTTER takes a photo");
    print_page(1);
    print_page(0);

    uint32_t power_since = 0, hold_since = 0, last_end = 0, last_state = 0;
    unsigned power_armed = 0, power_holding = 0, hold_armed = 0, holding = 0, hold_key = 0, said_wait = 0;
    const uint32_t hold_keys = APX_BUTTON_PRINT | APX_BUTTON_DOWN;
    for (;;) {
        poll();
        preview_poll();
        struct apx_buttons_info keys;
        apx_buttons_get_info(&keys);
        const int power = (keys.state & APX_BUTTON_POWER) != 0;
        if (!power) { power_armed = 1; power_holding = 0; }
        else if (power_armed) {
            if (!power_holding) { power_holding = 1; power_since = ms_now(); }
            else if (ms_now() - power_since >= POWER_OFF_MS) {
                printf("power off requested\n");
                (void)apx_power_off();          /* stops the capture (apx_camera_shutdown in capture_stock.c), cuts the power; returns only on failure */
                power_holding = 0; power_armed = 0;
            }
        }
        const uint32_t pressed = keys.state & ~last_state;
        last_state = keys.state;
        if (aborted) continue;
        /* PRINT (on a photo) or DOWN, alone, held 1 s, released since the last job, 5 s after the last job ended */
        const uint32_t hold = keys.state & hold_keys;
        if (!hold) { hold_armed = 1; holding = 0; said_wait = 0; }
        else if (hold_armed) {
            if (hold != APX_BUTTON_PRINT && hold != APX_BUTTON_DOWN) { hold_armed = 0; holding = 0; }
            else if (!holding || hold != hold_key) { holding = 1; hold_key = hold; hold_since = ms_now(); }
            else if (ms_now() - hold_since >= HOLD_MS) {
                hold_armed = 0; holding = 0;
                if (runs && ms_now() - last_end < REPEAT_MS) {
                    if (!said_wait) { printf("photo-print: ignored, the last job ended %lu ms ago (5000 needed); release and hold again\n", (unsigned long)(ms_now() - last_end)); said_wait = 1; }
                } else if (hold_key == APX_BUTTON_PRINT && !(state == FROZEN && photo_ok)) {
                    printf("photo-print: PRINT ignored: no photo on the screen (SHUTTER first)\n");
                } else {
                    run_once(hold_key == APX_BUTTON_PRINT, hold_key == APX_BUTTON_DOWN ? "DOWN" : "PRINT");
                    last_end = ms_now();
                }
            }
        }
        if (pressed & APX_BUTTON_SHUTTER) {
            if (state == RUNNING) take_photo();
            else if (state == FAILED) { restarts = 0; sensor_start(sensor_index); }
        } else if (pressed & APX_BUTTON_EXIT) {             /* BACK */
            if (state == FROZEN) live_resume();
        } else if (pressed & APX_BUTTON_UP) {
            for (unsigned p = 0; p < PAGES; ++p) { printf("---- photo-print, page %u of 3, repeated ----\n", p + 1u); print_page(p == 2 ? 2u : p ^ 1u); }
        } else if (pressed & APX_BUTTON_MODE) {             /* M: the other sensor while live (preview's switch), the status line otherwise */
            if (state == RUNNING || state == FAILED) { restarts = 0; sensor_start(sensor_index ^ 1u); }
            else status_line();
        }
    }
}
