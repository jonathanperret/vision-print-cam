/* sensorid: wake each of the two image sensors of the Vision Print Camera 211646 the way its stock firmware does, read the ID
 * register of the four stock sensor profiles, report on the USB log (tools/apxd.py logs), the UART and the screen, then put
 * everything back. RAM image, loaded like the DOOM build. Nothing here touches the flash, the SD card or the printer.
 *
 * Start-up is the DOOM port's (firmware/port/main.c): UART console, USB debug link, key ladder, screen.
 * The sensor side is sensor_stock.c, one stock address per register write.
 */
#include <stdarg.h>
#include <stdio.h>
#include <string.h>

#include <appotech/soc.h>
#include <appotech/usb.h>
#include <appotech/debug.h>
#include <appotech/buttons.h>
#include <appotech/display.h>
#include <appotech/power.h>
#include <appotech/uart.h>

#include "sensor_stock.h"

#ifndef SENSORID_PD1_HIGH_AT_EXIT
#define SENSORID_PD1_HIGH_AT_EXIT 1     /* 1: after restoring the entry state, drive PD1 high (sensor 0 in power-down) */
#endif
#ifndef SENSORID_I2C_OFF_AT_EXIT
#define SENSORID_I2C_OFF_AT_EXIT 0      /* 1: also run the stock "I2C off" (0x0202b648) at the end; 0: leave mux and enable as found */
#endif
#define POWER_OFF_MS 3000u

/* ------------------------------------------------------------------ polling, time */
static void poll(void) {
    apx_debug_poll();
    apx_buttons_poll();
    apx_display_poll();
    apx_maintenance();
}
static uint32_t ms_now(void) { const uint32_t t = apx_ticks(); return (t >> 12) * 125u + (((t & 4095u) * 125u) >> 12); }
static void flush_uart(void) {
    for (unsigned i = 0; i < 200000; i++) {
        struct apx_uart_info u;
        apx_uart_get_info(&u);
        if (!u.tx_queued) break;
        apx_uart_poll();
        apx_maintenance();
    }
}

/* ------------------------------------------------------------------ report: kept in RAM so that it can be printed again */
static char report[3072];
static unsigned report_length;
static void say(const char *format, ...) __attribute__((format(printf, 1, 2)));
static void say(const char *format, ...) {
    char line[160];
    va_list args; va_start(args, format);
    int n = vsnprintf(line, sizeof line, format, args);
    va_end(args);
    if (n < 0) return;
    if ((unsigned)n >= sizeof line) n = sizeof line - 1;
    if (report_length + (unsigned)n + 1 < sizeof report) { memcpy(report + report_length, line, (unsigned)n); report_length += (unsigned)n; report[report_length++] = '\n'; }
    printf("%s\n", line);
    flush_uart();
}
static void print_report_again(void) {
    printf("---- sensorid report, repeated ----\n");
    for (unsigned i = 0; i < report_length;) {
        unsigned n = 0;
        while (i + n < report_length && report[i + n] != '\n') ++n;
        printf("%.*s\n", (int)n, report + i);
        flush_uart();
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
static void screen_show(void) {
    /* The planes belong to the display while a transfer runs: wait for it (bounded), then redraw and queue. */
    for (uint32_t end = apx_ticks() + 16384u; apx_display_status() == APX_DISPLAY_BUSY && !apx_deadline_expired(end);) poll();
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
    for (uint32_t end = apx_ticks() + 16384u; apx_display_status() == APX_DISPLAY_BUSY && !apx_deadline_expired(end);) poll();
}

/* ------------------------------------------------------------------ the experiment */
static char phase_letter(const struct stk_phase *p) { return "ANT-"[p->result & 3u]; }
static unsigned matches;

static void probe_sensor(unsigned index, unsigned first_row) {
    struct stk_phase first_stop;
    struct stk_id_read reads[STK_PROFILES];
    struct stk_scan scans[3];
    static const uint8_t scan_addresses[3] = {0xdc, 0x78, 0x42};
    uint32_t after[STK_REGS];

    say("S%u: select (stock 0x0204%s), MCLK 16 MHz, I2C 200 kHz", index, index ? "90a0" : "9110");
    /* No logging between here and the last bus transaction: the stock sequence runs without interruption. */
    stk_select(index);
    stk_bus_setup(&first_stop);
    for (unsigned n = 0; n < STK_PROFILES; ++n) stk_id_read(&stk_profiles[n], &reads[n]);
    for (unsigned n = 0; n < 3; ++n) stk_address_scan(scan_addresses[n], &scans[n]);
    stk_snapshot(after);

    say("S%u: first STOP %c st=%02x; 8868=%08lx 8348=%08lx 884c=%08lx 9090=%lx 9094=%lx 800c=%04lx 804c=%04lx 810c=%04lx", index,
        phase_letter(&first_stop), first_stop.status, (unsigned long)after[0], (unsigned long)after[1], (unsigned long)after[4],
        (unsigned long)after[5], (unsigned long)after[6], (unsigned long)after[10], (unsigned long)after[11], (unsigned long)after[14]);
    for (unsigned n = 0; n < STK_PROFILES; ++n) {
        const struct stk_profile *p = &stk_profiles[n];
        const struct stk_id_read *r = &reads[n];
        const int have = r->data.result == STK_ACK || r->data.result == STK_NACK;
        const int match = have && r->address_w.result == STK_ACK && r->address_r.result == STK_ACK && r->value == p->id;
        char value[3] = "--";
        if (have) snprintf(value, sizeof value, "%02x", r->value);
        if (match) ++matches;
        say("S%u id %02x @%02x/%02x reg %02x: addrW %c(%02x) reg %c(%02x) stop %c addrR %c(%02x) data %c(%02x) stop %c -> read %s%s", index,
            p->id, p->write_address, p->read_address, p->id_register,
            phase_letter(&r->address_w), r->address_w.status, phase_letter(&r->reg), r->reg.status, phase_letter(&r->stop1),
            phase_letter(&r->address_r), r->address_r.status, phase_letter(&r->data), r->data.status, phase_letter(&r->stop2),
            value, match ? " MATCH" : "");
        screen_line(first_row + n, "S%u %02X@%02X %02X:%c%c%c %s%s", index, p->id, p->write_address, p->id_register,
                    phase_letter(&r->address_w), phase_letter(&r->reg), phase_letter(&r->address_r), value, match ? " MATCH" : "");
    }
    say("S%u scan: dc %c(%02x)  78 %c(%02x)  42 %c(%02x)   (A ack, N nack, T timeout, - not done)", index,
        phase_letter(&scans[0].address_w), scans[0].address_w.status, phase_letter(&scans[1].address_w), scans[1].address_w.status,
        phase_letter(&scans[2].address_w), scans[2].address_w.status);
    screen_line(first_row + 4, "S%u SCAN DC:%c 78:%c 42:%c", index, phase_letter(&scans[0].address_w), phase_letter(&scans[1].address_w),
                phase_letter(&scans[2].address_w));
    screen_show();
}

static void experiment(void) {
    uint32_t entry[STK_REGS], leave[STK_REGS];
    stk_snapshot(entry);
    say("sensorid build %s: entry 8868=%08lx (selector 0 code %lu %s, selector 1 %s) 8348=%08lx PB level %04lx dir %04lx", APX_BUILD_ID,
        (unsigned long)entry[0], (unsigned long)(entry[0] & 31u), (entry[0] & 0x20u) ? "on" : "off", (entry[0] & 0x1000u) ? "on" : "off",
        (unsigned long)entry[1], (unsigned long)entry[19], (unsigned long)entry[20]);
    screen_line(0, "SENSOR ID  %.14s", APX_BUILD_ID);
    screen_line(1, "8868=%08lX 8348=%04lX", (unsigned long)entry[0], (unsigned long)entry[1]);
    if (stk_printer_supply_high()) {
        /* The stock firmware only runs the sensor bus with the print head supply (PB6) low. Read only; nothing was written. */
        say("ABORT: PB6 (print head supply) reads high. Sensor bus not touched.");
        screen_line(3, "ABORT: PB6 HIGH");
        screen_line(4, "NOTHING WAS CHANGED");
        tint_v = 200; tint_u = 100; screen_show();
        return;
    }
    if (entry[20] & 0x40u) say("note: PB6 is an input (direction bit set) and reads low");
    screen_line(2, "PROBING...");
    screen_show();

    probe_sensor(0, 2);
    probe_sensor(1, 7);

    stk_restore(entry);
#if SENSORID_PD1_HIGH_AT_EXIT
    stk_sensor0_power_down();
#endif
#if SENSORID_I2C_OFF_AT_EXIT
    stk_i2c_off();
#endif
    stk_snapshot(leave);

    /* Differences that are meant: the controller's command, status and data registers (they cannot be "put back"), and PD1's bit when
     * it is left driven high. Anything else is counted as unexplained. */
    unsigned different = 0, unexplained = 0;
    say("reg   entry    exit");
    for (unsigned i = 0; i < STK_REGS; ++i) {
        const uint32_t reg = stk_regs[i], changed = entry[i] ^ leave[i];
        uint32_t meant = 0;
        if (reg == 0x90a0 || reg == 0x90a4 || reg == 0x9098) meant = 0xffffffffu;
        if (SENSORID_PD1_HIGH_AT_EXIT && reg >= 0x8000 && reg < 0x8400 && ((reg >> 2) & 15u) == 3u) meant |= 2u;
        if (SENSORID_I2C_OFF_AT_EXIT && reg == 0x8348) meant |= 7u;
        if (SENSORID_I2C_OFF_AT_EXIT && reg == 0x9094) meant |= 0x80u;
        different += changed != 0;
        unexplained += (changed & ~meant) != 0;
        say("%04lx %08lx %08lx%s", (unsigned long)reg, (unsigned long)entry[i], (unsigned long)leave[i], !changed ? "" : (changed & ~meant) ? " * UNEXPLAINED" : " *");
    }
    say("exit: %u of %u registers differ from entry, %u unexplained", different, (unsigned)STK_REGS, unexplained);
    say("exit: PD1 %s; 8868 selector 1 %s (as found)", SENSORID_PD1_HIGH_AT_EXIT ? "driven high (sensor 0 in power-down)" : "as found",
        (leave[0] & 0x1000u) ? "on (sensor 1 in power-down)" : "OFF (sensor 1 NOT in power-down)");
    say("sensorid: done, %u id match(es). Any key but POWER prints this report again; POWER held 3 s powers off.", matches);
    screen_line(12, "EXIT: %u UNEXPLAINED DIFF", unexplained);
    screen_line(13, "%u MATCH. POWER 3S = OFF", matches);
    if (unexplained) { tint_v = 200; tint_u = 100; }
    else if (matches) { tint_v = 90; tint_u = 100; }      /* green-ish: at least one ID matched */
    screen_show();
}

int main(void) {
    if (!apx_uart_init(115200, 6, -1)) apx_uart_console_enable(1);
    printf("SENSORID: main\n"); flush_uart();
    apx_usb_init();
    printf("SENSORID: usb up\n"); flush_uart();
    apx_buttons_init();
    apx_display_init();
    for (uint32_t end = apx_ticks() + 3u * 32768u; apx_display_status() != APX_DISPLAY_READY;) {     /* the panel needs about 0.5 s */
        poll();
        if (apx_display_status() == APX_DISPLAY_ERROR) { printf("display init failed\n"); break; }
        if (apx_deadline_expired(end)) { printf("display init timed out\n"); break; }
    }
    printf("SENSORID: display %s\n", apx_display_status() == APX_DISPLAY_READY ? "ready" : "NOT ready"); flush_uart();

    experiment();

    /* Idle: keep USB, keys, screen and the watchdog served. POWER held 3 s powers off (the key that started us must be released first). */
    uint32_t power_since = 0, last_state = 0;
    unsigned armed = 0, holding = 0;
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
        if (others && !(last_state & ~(uint32_t)APX_BUTTON_POWER)) print_report_again();
        last_state = keys.state;
    }
}
