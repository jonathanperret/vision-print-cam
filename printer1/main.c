/* printer1: the first, unpowered printer experiment on the Vision Print Camera 211646. RAM image, loaded like the DOOM build.
 *
 *   1. record the printer pins' registers as this image finds them (before the SDK's UART, USB, keys and screen are started), again after
 *      that start-up, and at the end;
 *   2. stop if the head supply PB6 reads high;
 *   3. drive the head strobe PA9 low (the only printer output this image drives, and only low);
 *   4. read the head thermistor (PA6 with its pull-up, ADC channel 1) 21 times over 2 s, then put PA6 back;
 *   5. time the stock firmware's two busy loops (stock_loops.S) with timer 3, itself measured against the 32768 Hz reference;
 *   6. report on the USB log (tools/apxd.py logs), the UART and the screen; stay alive; POWER held 3 s powers off.
 *
 * The head supply is never switched on: nothing here writes bank B, D or E. No flash, SD, I2C, camera or printer driver is linked.
 * All register writes of the experiment are in printer_stock.c; this file has none (check_disasm.py checks that).
 */
#include <stdarg.h>
#include <stdio.h>
#include <string.h>

#include <appotech/soc.h>
#include <appotech/usb.h>
#include <appotech/debug.h>
#include <appotech/adc.h>
#include <appotech/buttons.h>
#include <appotech/clock.h>
#include <appotech/display.h>
#include <appotech/power.h>
#include <appotech/uart.h>
#include <appotech/watchdog.h>

#include "printer_stock.h"

#define POWER_OFF_MS 3000u
#define THERMISTOR_READINGS 20u
#define REPEATS 5u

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

/* ------------------------------------------------------------------ report: two pages kept in RAM. The SDK's log ring holds 4096 bytes,
 * so the pages are printed one at a time: both at the end of the experiment (registers first, results last, so that the results are whole
 * in the ring), then one per key press. */
#define PAGES 2u
static char page[PAGES][3400];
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
static void progress(const char *what) { printf("printer1: %s\n", what); flush_uart(); }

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
    /* The planes belong to the display while a transfer runs: wait for it (bounded), then redraw and queue. */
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
static struct pst_snapshot found, started, leaving;     /* at the top of main; after the SDK start-up; at the end */
enum { K_LEVEL, K_DIR, K_PULLUP, K_PULLDOWN, K_8100, K_8140, K_FORCE_HIGH, K_FORCE_LOW, K_8380 };
static unsigned bit_of(const struct pst_snapshot *s, unsigned kind, const struct pst_pin *pin) { return (s->pins[kind][pin->bank] >> pin->bit) & 1u; }
static uint32_t other(const struct pst_snapshot *s, uint16_t reg) {
    for (unsigned i = 0; i < PST_OTHERS; ++i) if (pst_other_regs[i] == reg) return s->other[i];
    return 0xdeadbeefu;
}
#define T10(x) (unsigned long)((x) / 10u), (unsigned long)((x) % 10u)
static uint32_t tenth_us(uint32_t counts_sum, uint32_t repeats, uint32_t hz) { return (uint32_t)(((uint64_t)counts_sum * 10000000u + (uint64_t)hz * repeats / 2u) / ((uint64_t)hz * repeats)); }

/* Time one function for each argument of a list, REPEATS times each, with timer 3. sum[i] = total counts. One report line per argument. */
static void time_series(const char *name, void (*function)(uint32_t), const uint32_t *arguments, unsigned count, uint32_t hz, uint32_t *sum) {
    for (unsigned i = 0; i < count; ++i) {
        uint32_t c[REPEATS], lowest = 0xffffffffu, highest = 0;
        sum[i] = 0;
        for (unsigned r = 0; r < REPEATS; ++r) {
            apx_watchdog_feed();
            c[r] = pst_time_counts(function, arguments[i]);
            sum[i] += c[r];
            if (c[r] < lowest) lowest = c[r];
            if (c[r] > highest) highest = c[r];
            poll();
        }
        say(0, "%s(%lu): counts %lu %lu %lu %lu %lu = %lu.%lu .. %lu.%lu us, mean %lu.%lu us", name, (unsigned long)arguments[i],
            (unsigned long)c[0], (unsigned long)c[1], (unsigned long)c[2], (unsigned long)c[3], (unsigned long)c[4],
            T10(tenth_us(lowest, 1, hz)), T10(tenth_us(highest, 1, hz)), T10(tenth_us(sum[i], REPEATS, hz)));
    }
}

static void registers_page(int with_exit) {
    static const char bank_letter[PST_BANKS] = {'A', 'B', 'D', 'E'};
    unsigned different = 0, unexplained = 0, forbidden = 0;
    say(1, "printer1 build %s: registers (page 2 of 2). Columns: found / after SDK start-up%s", APX_BUILD_ID, with_exit ? " / exit" : "");
    say(1, "found = at the top of main: after the BootROM loader and the SDK's clock, cache and watchdog set-up, nothing else");
    for (unsigned i = 0; i < PST_PINS; ++i) {
        const struct pst_pin *p = &pst_pins[i];
        say(1, "%-10s found: level %u %s pu %u pd %u 8100 %u 8140 %u fhi %u flo %u 8380 %u", p->name, bit_of(&found, K_LEVEL, p),
            bit_of(&found, K_DIR, p) ? "in " : "out", bit_of(&found, K_PULLUP, p), bit_of(&found, K_PULLDOWN, p), bit_of(&found, K_8100, p),
            bit_of(&found, K_8140, p), bit_of(&found, K_FORCE_HIGH, p), bit_of(&found, K_FORCE_LOW, p), bit_of(&found, K_8380, p));
    }
    for (unsigned k = 0; k < PST_KINDS; ++k) {
        char line[120]; unsigned n = (unsigned)snprintf(line, sizeof line, "%04x %s", pst_kind_base[k], pst_kind_name[k]);
        for (unsigned b = 0; b < PST_BANKS; ++b) {
            /* meant to differ between "after start-up" and exit: PA9 (this experiment); PE1..PE4 are the screen's pins and move with every frame */
            const uint32_t meant = b == 0 ? 0x0200u : b == 3 ? 0x001eu : 0u;
            /* must not differ between found and exit, whoever writes: PA3 PA6, PB0 PB1 PB5 PB6, PD0 PD13 PD15, PE10 PE11 PE15 */
            const uint32_t keep = b == 0 ? 0x0048u : b == 1 ? 0x0063u : b == 2 ? 0xa001u : 0x8c00u;
            const uint32_t changed = with_exit ? started.pins[k][b] ^ leaving.pins[k][b] : 0;
            different += changed != 0; unexplained += (changed & ~meant) != 0;
            if (with_exit && ((found.pins[k][b] ^ leaving.pins[k][b]) & keep)) ++forbidden;
            n += (unsigned)snprintf(line + n, sizeof line - n, " %c %04lx %04lx", bank_letter[b], (unsigned long)found.pins[k][b], (unsigned long)started.pins[k][b]);
            if (with_exit) n += (unsigned)snprintf(line + n, sizeof line - n, " %04lx%s", (unsigned long)leaving.pins[k][b], !changed ? "" : (changed & ~meant) ? "!" : "*");
        }
        say(1, "%s", line);
    }
    for (unsigned i = 0; i < PST_OTHERS; ++i) {
        const uint16_t reg = pst_other_regs[i];
        const int moving = reg == 0x9170 || reg == 0x9178 || reg == 0x9834;      /* ADC control and result, a running counter */
        const uint32_t changed = with_exit ? started.other[i] ^ leaving.other[i] : 0;
        different += changed != 0; unexplained += changed && !moving;
        if (with_exit) say(1, "%04x %08lx %08lx %08lx%s", reg, (unsigned long)found.other[i], (unsigned long)started.other[i], (unsigned long)leaving.other[i],
                           !changed ? "" : moving ? " *" : " !");
        else say(1, "%04x %08lx %08lx", reg, (unsigned long)found.other[i], (unsigned long)started.other[i]);
    }
    say(1, "8858 885c 1800 2000: SDK start-up values already in 'found' (loader: 1623 0b71b000, caches off). 9170 9174: the SDK's ADC driver");
    if (with_exit) {
        say(1, "exit against after-start-up: %u registers differ (* meant: PA9, screen pins PE1..4, ADC, counter), %u unexplained (!)", different, unexplained);
        say(1, "PA3 PA6 PB0 PB1 PB5 PB6 PD0 PD13 PD15 PE10 PE11 PE15, exit against found, all nine registers: %s", forbidden ? "CHANGED" : "unchanged");
        screen_line(11, "EXIT: %u UNEXPLAINED DIFF", unexplained);
        screen_line(12, "OTHER PRINTER PINS %s", forbidden ? "CHANGED" : "SAME");
        if (unexplained || forbidden) { tint_v = 200; tint_u = 100; }
    }
}

static void experiment(void) {
    struct apx_clock_info clock;
    apx_clock_get_info(&clock);
    const struct pst_pin *supply = &pst_pins[0], *strobe = &pst_pins[1], *paper = &pst_pins[9], *thermistor = &pst_pins[10];

    say(0, "printer1 build %s: results (page 1 of 2; any key but POWER prints the other page)", APX_BUILD_ID);
    say(0, "clock: 8858=%lx 885c=%08lx (stock bootstrap, flash 0x15f4..0x1618: 1123 112a8800) 884c=%08lx; SDK loop %lu -> %lu ticks, error %lu",
        (unsigned long)clock.pll1_control, (unsigned long)clock.pll1_coefficient, (unsigned long)other(&started, 0x884c),
        (unsigned long)clock.baseline_loop_ticks, (unsigned long)clock.active_loop_ticks, (unsigned long)clock.error);
    say(0, "caches: 1800=%lx 2000=%lx (stock 0x0202733c, 0x02027380 set bit 0 of both)", (unsigned long)other(&started, 0x1800), (unsigned long)other(&started, 0x2000));
    screen_line(0, "PRINTER1 %.14s", APX_BUILD_ID);

    /* 2. the head supply must be off. Read only. */
    say(0, "PB6 supply: found level %u %s; now level %u", bit_of(&found, K_LEVEL, supply), bit_of(&found, K_DIR, supply) ? "INPUT" : "output", pst_supply_high());
    if (pst_supply_high() || bit_of(&found, K_LEVEL, supply)) {
        say(0, "ABORT: PB6 (print head supply) reads high. Nothing on the printer side was written.");
        screen_line(2, "ABORT: PB6 HIGH");
        screen_line(3, "NOTHING WAS CHANGED");
        tint_v = 200; tint_u = 100;
        registers_page(0);
        return;
    }
    screen_line(1, "PB6 LOW. WORKING...");
    screen_show();

    /* 3. strobe low */
    progress("PA9 low");
    const unsigned strobe_before = (unsigned)pst_strobe_reads_high();
    pst_strobe_low();
    const uint32_t a_level = apx_spr_read(0x8000), a_direction = apx_spr_read(0x8040);
    say(0, "PA9 strobe: found level %u %s (after start-up %u); driven low as stock 0x02049a30, 0x0204ab20, 0x0204ab30; now level %lu %s", bit_of(&found, K_LEVEL, strobe),
        bit_of(&found, K_DIR, strobe) ? "input" : "output", strobe_before, (unsigned long)((a_level >> 9) & 1u), (a_direction >> 9) & 1u ? "INPUT" : "output");
    screen_line(1, "PB6 LOW  PA9 %u>%lu %s", bit_of(&found, K_LEVEL, strobe), (unsigned long)((a_level >> 9) & 1u), (a_direction >> 9) & 1u ? "IN?" : "OUT");

    /* 4. thermistor: stock 0x02049a48. One reading at once (the stock code reads straight after the pin set-up), then 20, 100 ms apart. */
    progress("thermistor");
    uint16_t first = 0, reading[THERMISTOR_READINGS];
    unsigned lowest = 0xffff, highest = 0, sum = 0, failed = 0;
    apx_adc_acquire(APX_ADC_PRINTER);
    pst_thermistor_pin_setup();
    int error = pst_thermistor_read(&first);
    if (error) ++failed;
    for (unsigned i = 0; i < THERMISTOR_READINGS; ++i) {
        wait_ms(100);
        reading[i] = 0xffff;
        if (pst_thermistor_read(&reading[i])) { ++failed; continue; }
        if (reading[i] < lowest) lowest = reading[i];
        if (reading[i] > highest) highest = reading[i];
        sum += reading[i];
    }
    pst_thermistor_pin_restore(&started);
    apx_adc_release(APX_ADC_PRINTER);
    {
        char line[160]; unsigned n = 0;
        for (unsigned i = 0; i < THERMISTOR_READINGS; ++i) n += (unsigned)snprintf(line + n, sizeof line - n, " %u", reading[i]);
        say(0, "thermistor, ADC channel 1, PA6 input with pull-up (stock 0x02049a48), supply OFF: first reading %u (error %d), then every 100 ms:", first, error);
        say(0, "%s", line);
    }
    const unsigned good = THERMISTOR_READINGS - (failed - (error ? 1u : 0u));
    if (good) {
        const unsigned mean10 = (sum * 10u + good / 2u) / good, band = pst_temperature_band((mean10 + 5u) / 10u);
        say(0, "thermistor: min %u max %u mean %u.%u of %u (%u failed) -> stock band %u = ADC %u..%u", lowest, highest, mean10 / 10u, mean10 % 10u, good, failed, band,
            band == 8 ? 0u : pst_band_limit[7u - band] + 1u, band == 0 ? 1023u : (unsigned)pst_band_limit[8u - band]);
        screen_line(2, "TH %u..%u AVG %u.%u", lowest, highest, mean10 / 10u, mean10 % 10u);
        screen_line(3, "STOCK BAND %u%s", band, band == 8 ? " (REFUSED)" : "");
    } else {
        say(0, "thermistor: no reading (%u failed)", failed);
        screen_line(2, "TH: NO READING");
    }
    say(0, "stock bands: <=404 8 (refused, code 9), <=449 7, <=499 6, <=549 5, <=599 4, <=649 3, <=699 2, <=749 1, above 0");
    say(0, "by the code (internal pull-up, 10 bits): open thermistor reads near 1023 (band 0, longest strobes), shorted to ground near 0 (band 8)");
    say(0, "PA6 put back: 8040 bit 6 = %lu, 8080 bit 6 = %lu (after start-up %u, %u)", (unsigned long)((apx_spr_read(0x8040) >> 6) & 1u), (unsigned long)((apx_spr_read(0x8080) >> 6) & 1u),
        bit_of(&started, K_DIR, thermistor), bit_of(&started, K_PULLUP, thermistor));
    screen_show();

    /* 5. the stock busy loops, timed with timer 3 */
    progress("timing");
    display_idle();                                  /* no screen transfer while timing */
    uint32_t saved_timer[3], calibration[3], hz = 0;
    pst_timer3_start(saved_timer);
    for (unsigned i = 0; i < 3; ++i) { apx_watchdog_feed(); calibration[i] = pst_timer3_counts_per_1024_ticks(); hz += calibration[i] * 32u; poll(); }
    hz /= 3u;
    say(0, "timer 3 (9830=3809, stock 0x02029158 format): %lu %lu %lu counts in 1024 reference ticks -> %lu Hz (144 MHz / 128 = 1125000)",
        (unsigned long)calibration[0], (unsigned long)calibration[1], (unsigned long)calibration[2], (unsigned long)hz);
    if (hz < 100000u || hz > 20000000u) {
        say(0, "timer 3 does not count as expected: loop timing skipped");
        screen_line(4, "TIMER 3 BAD: %lu", (unsigned long)hz);
    } else {
        static const uint32_t units[4] = {0, 100, 1000, 8000}, millis[4] = {0, 1, 5, 20};
        uint32_t sum20[4], sum_ms[4];
        time_series("d20", pst_stock_delay20, units, 4, hz, sum20);
        time_series("dms", pst_stock_delay_ms, millis, 4, hz, sum_ms);
        /* slope between the longest run and the empty call, in picoseconds per unit; one loop pass is a twentieth (d20) or a 16000th (dms) */
        const uint32_t unit_ps = (uint32_t)((uint64_t)(sum20[3] - sum20[0]) * 1000000000000ull / ((uint64_t)hz * REPEATS * 8000u));
        const uint32_t ms_tenth_us = (uint32_t)((uint64_t)(sum_ms[3] - sum_ms[0]) * 10000000u / ((uint64_t)hz * REPEATS * 20u));
        const uint32_t pass_ps = (uint32_t)((uint64_t)(sum_ms[3] - sum_ms[0]) * 1000000000000ull / ((uint64_t)hz * REPEATS * 320000u));
        say(0, "d20: %lu.%03lu ns per unit of 20 passes (slope 0 -> 8000; vendor nominal 1250.000); pass %lu.%03lu ns", (unsigned long)(unit_ps / 1000u), (unsigned long)(unit_ps % 1000u),
            (unsigned long)(unit_ps / 20u / 1000u), (unsigned long)(unit_ps / 20u % 1000u));
        say(0, "dms: %lu.%lu us per nominal ms of 16000 passes (slope 0 -> 20); pass %lu.%03lu ns (vendor nominal 62.500)", T10(ms_tenth_us), (unsigned long)(pass_ps / 1000u), (unsigned long)(pass_ps % 1000u));
        screen_line(4, "T3 %lu HZ", (unsigned long)hz);
        screen_line(5, "D20 UNIT %lu.%03lu NS", (unsigned long)(unit_ps / 1000u), (unsigned long)(unit_ps % 1000u));
        screen_line(6, "D20(8000) %lu.%lu US", T10(tenth_us(sum20[3], REPEATS, hz)));
        screen_line(7, "DELAY MS(1) %lu.%lu US", T10(ms_tenth_us));
        /* the same loop against the reference counter alone, without timer 3 */
        uint32_t ticks[4], total = 0;
        for (unsigned i = 0; i < 4; ++i) { apx_watchdog_feed(); ticks[i] = pst_time_ticks(pst_stock_delay_ms, 50); total += ticks[i]; poll(); }
        const uint32_t check_tenth_us = (uint32_t)((uint64_t)total * 10000000u / (32768u * 4u * 50u));
        say(0, "check without timer 3: dms(50) took %lu %lu %lu %lu reference ticks (30.5 us each) -> %lu.%lu us per nominal ms",
            (unsigned long)ticks[0], (unsigned long)ticks[1], (unsigned long)ticks[2], (unsigned long)ticks[3], T10(check_tenth_us));
        screen_line(8, "REF CHECK %lu.%lu US", T10(check_tenth_us));
    }
    pst_timer3_restore(saved_timer);
    say(0, "timed here with the PLL pair and caches above, interrupts off, code and stack in cached RAM");
    say(0, "stock: same PLL pair and cache set-up by its code; it masks 13 interrupt sources while printing (0x02049fe0), not all");

    /* 6. paper sensor: what was found, for the record */
    say(0, "PA7 paper (NOT valid: supply off; stock reads it at 0x02049aec with PB6 high): found level %u %s pu %u; UART TX now",
        bit_of(&found, K_LEVEL, paper), bit_of(&found, K_DIR, paper) ? "input" : "output", bit_of(&found, K_PULLUP, paper));
    say(0, "battery level: not read (the stock print job takes it from RAM byte 0x02083d25, 0x0204af78, kept by its battery code)");
    screen_line(9, "PA7 FOUND %u %s", bit_of(&found, K_LEVEL, paper), bit_of(&found, K_DIR, paper) ? "IN" : "OUT");

    /* 7. exit state */
    pst_snapshot(&leaving);
    registers_page(1);
    say(0, "left: PA9 output low; PA6, timer 3 as found; PB6 not touched (reads %u). Pages: %u + %u bytes. POWER held 3 s powers off.", pst_supply_high(), page_length[0] + 130u, page_length[1]);
}

int main(void) {
    pst_snapshot(&found);                               /* before anything else: reads only */
    if (!apx_uart_init(115200, 6, -1)) apx_uart_console_enable(1);
    printf("PRINTER1: main\n"); flush_uart();
    apx_usb_init();
    printf("PRINTER1: usb up\n"); flush_uart();
    apx_buttons_init();
    apx_display_init();
    for (uint32_t end = apx_ticks() + 3u * 32768u; apx_display_status() != APX_DISPLAY_READY;) {     /* the panel needs about 0.5 s */
        poll();
        if (apx_display_status() == APX_DISPLAY_ERROR) { printf("display init failed\n"); break; }
        if (apx_deadline_expired(end)) { printf("display init timed out\n"); break; }
    }
    printf("PRINTER1: display %s\n", apx_display_status() == APX_DISPLAY_READY ? "ready" : "NOT ready"); flush_uart();
    wait_ms(50);                                        /* a few key-ladder conversions, so that the ADC registers show the SDK's values */
    pst_snapshot(&started);

    experiment();
    screen_line(13, "KEY: LOG PAGE");
    screen_line(14, "POWER 3S = OFF");
    screen_show();
    print_page(1);
    print_page(0);

    /* Idle: keep USB, keys, screen and the watchdog served. POWER held 3 s powers off (the key that started us must be released first). */
    uint32_t power_since = 0, last_state = 0;
    unsigned armed = 0, holding = 0, next_page = 1;
    for (;;) {
        poll();
        struct apx_buttons_info keys;
        apx_buttons_get_info(&keys);
        const int power = (keys.state & APX_BUTTON_POWER) != 0;
        if (!power) { armed = 1; holding = 0; }
        else if (armed) {
            if (!holding) { holding = 1; power_since = ms_now(); }
            else if (ms_now() - power_since >= POWER_OFF_MS) {
                printf("power off requested\n");
                (void)apx_power_off();          /* waits for the key to be released, then cuts the power; returns only on failure */
                holding = 0; armed = 0;
            }
        }
        const uint32_t others = keys.state & ~(uint32_t)APX_BUTTON_POWER;
        if (others && !(last_state & ~(uint32_t)APX_BUTTON_POWER)) {
            printf("---- printer1, page %u of 2, repeated ----\n", next_page + 1u);
            print_page(next_page);
            next_page ^= 1u;
        }
        last_state = keys.state;
    }
}
