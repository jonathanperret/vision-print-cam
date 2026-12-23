/* preview: live picture from the image sensors of the Vision Print Camera 211646 on its screen. RAM image, loaded like the DOOM build
 * and like sensorid (tools/ramlaunch.py). Nothing here touches the flash, the SD card or the printer.
 *
 * Start-up is sensorid's (the DOOM port's): UART console, USB debug link, key ladder, screen. Then, for the selected sensor, the order of
 * the stock firmware's sensor switch 0x02049570: capture off, sensor select and wake-up, ID probe, register table, capture set-up, scaler,
 * orientation, 400 ms, capture on. sensor_stock.c and capture_stock.c hold the register writes, each with its stock address.
 * The scaled 320 x 240 NV21 frames are captured into two buffers in turn (the SDK's camera_files.c way). Each is turned by a quarter
 * into a 240 x 320 buffer in the panel's own line order and sent with MADCTL 00, started at the panel's tearing-effect event: what the
 * stock firmware does (panel table 35 00 and 36 00, frame trigger in its TE handler 0x02033a60), against the tearing seen when the
 * frames were written across the panel's scan (MADCTL a0). See "the screen" below.
 *
 * Keys: SHUTTER or M  other sensor            BACK  keep a copy of the next frame for fetch_frame.py
 *       UP            print the report again  DOWN  print the status lines      POWER held 3 s  power off        PRINT  nothing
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
#include "capture_stock.h"

#define POWER_OFF_MS 3000u
#define W 320u
#define H 240u
#define PITCH 320u
#define FRAME_BYTES (PITCH * H * 3u / 2u)            /* 115200: Y plane, then interleaved V,U */
#define TICKS_PER_S 32768u
#define FRAME_TIMEOUT_TICKS TICKS_PER_S              /* SDK: camera.c gives a frame one second */
#define AUTO_RESTARTS 2u                             /* complete restarts tried by itself when no frame arrives */
#define SNAPSHOT_AUTO_FRAME 30u                      /* the frame kept for fetch_frame.py after every sensor start (exposure has settled by then) */

/* ------------------------------------------------------------------ buffers (EXTRA_RAM, see preview.ld) */
static uint8_t frame[2][FRAME_BYTES] __attribute__((section(".screen_buffer"), aligned(32)));   /* capture destinations, in turn */
static uint8_t text_frame[FRAME_BYTES] __attribute__((section(".screen_buffer"), aligned(32))); /* the message screen */
static uint8_t snapshot_frame[FRAME_BYTES] __attribute__((section(".screen_buffer"), aligned(32)));
/* What the screen is sent: the picture turned into the panel's 240 x 320, its lines in the order the panel scans them. */
#define PANEL_W 240u
#define PANEL_H 320u
#define PANEL_PITCH 256u                             /* the display driver wants a multiple of 32 */
static uint8_t panel_frame[PANEL_PITCH * PANEL_H * 3u / 2u] __attribute__((section(".screen_buffer"), aligned(32)));
/* What fetch_frame.py reads over the debug link (it finds this by its symbol in build/preview.elf). sequence is odd while the copy is
 * being made and goes up by 2 for every copy. */
struct preview_snapshot { uint32_t magic, sequence, sensor, frame_number, width, height, pitch, bytes, data, ticks; };
struct preview_snapshot preview_snapshot = { .magic = 0x53435056u /* "VPCS" */, .width = W, .height = H, .pitch = PITCH, .bytes = FRAME_BYTES };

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

/* ------------------------------------------------------------------ report: kept in RAM so that it can be printed again (UP) */
static char report[4096];
static unsigned report_length, report_dropped;
static void say(const char *format, ...) __attribute__((format(printf, 1, 2)));
static void say(const char *format, ...) {
    char line[200];
    va_list args; va_start(args, format);
    int n = vsnprintf(line, sizeof line, format, args);
    va_end(args);
    if (n < 0) return;
    if ((unsigned)n >= sizeof line) n = sizeof line - 1;
    if (report_length + (unsigned)n + 1 < sizeof report) { memcpy(report + report_length, line, (unsigned)n); report_length += (unsigned)n; report[report_length++] = '\n'; }
    else ++report_dropped;
    printf("%s\n", line);
    flush_uart();
}
static void print_report_again(void) {
    printf("---- preview report, repeated (%u later lines not kept) ----\n", report_dropped);
    for (unsigned i = 0; i < report_length;) {
        unsigned n = 0;
        while (i + n < report_length && report[i + n] != '\n') ++n;
        printf("%.*s\n", (int)n, report + i);
        flush_uart();
        i += n + 1;
    }
}

/* ------------------------------------------------------------------ text */
static const uint8_t font[59][5] = {
#include "font.inc"
};
/* One line of 5 x 7 characters, doubled, into a Y plane. shadow: also darken the pixels right and below, so that it reads on any picture. */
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

/* ------------------------------------------------------------------ the screen
 * Held normally, the panel's origin is at the top right, its 240 axis runs down and its 320 axis from right to left (AGENTS.md, owner's
 * photo of the lcdprobe bands, MADCTL 00). So picture point (x, y) is panel point (column y, line 319 - x). In blocks of 16 x 32, so
 * that the lines read and written at a time stay few. */
static uint32_t turn_ticks;                  /* how long the last turn took */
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
/* The display driver owns the planes of a queued frame until it stops being busy: that is panel_frame, never a capture buffer. */
static const uint8_t *shown;                 /* the frame the display is sending, or NULL */
static void display_release(void);
static int display_send(const uint8_t *planes) {
    if (apx_display_status() != APX_DISPLAY_READY) return -1;
    turn_to_panel(planes);
    if (apx_display_blit_nv21(0, 0, PANEL_W, PANEL_H, panel_frame, panel_frame + PANEL_PITCH * PANEL_H, PANEL_PITCH)) return -1;
    shown = panel_frame;
    return 0;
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
/* Draw the message screen and queue it. Waits (bounded) for a transfer in progress, before and after. */
static void screen_show(void) {
    for (uint32_t end = apx_ticks() + TICKS_PER_S / 2u; apx_display_status() == APX_DISPLAY_BUSY && !apx_deadline_expired(end);) poll();
    display_release();
    if (apx_display_status() != APX_DISPLAY_READY) return;
    memset(text_frame, 0x10, PITCH * H);
    for (unsigned i = 0; i < PITCH * H / 2u; i += 2) { text_frame[PITCH * H + i] = tint_v; text_frame[PITCH * H + i + 1] = tint_u; }
    for (unsigned row = 0; row < ROWS; ++row) draw_text(text_frame, 4, row * 16u + 1u, text[row], 0);
    (void)display_send(text_frame);
    for (uint32_t end = apx_ticks() + TICKS_PER_S / 2u; apx_display_status() == APX_DISPLAY_BUSY && !apx_deadline_expired(end);) poll();
    display_release();
}

/* ------------------------------------------------------------------ the preview */
enum { IDLE, RUNNING, FAILED, ABORTED };
static unsigned state = IDLE, sensor_index, restarts;
static int armed = -1, pending = -1;                 /* index of the frame buffer being captured into / complete and waiting for the screen */
static uint32_t armed_since, started_at, frames, frames_total, late_arms, capture_errors, last_error_status;
static uint32_t fps_window_start, fps_window_frames, fps_tenths;
static unsigned snapshot_wanted;
static const char *const result_names[4] = {"ack", "NACK", "TIMEOUT", "-"};

/* A capture destination must hold no cached data when the DMA writes into it. SDK: camera.c cleans and invalidates before every start. */
static void frame_prepare(unsigned n) { (void)apx_dma_clean(frame[n], FRAME_BYTES); (void)apx_dma_invalidate(frame[n], FRAME_BYTES); }
static int frame_free(unsigned n) { return pending != (int)n; }
static void display_release(void) {
    if (shown && apx_display_status() != APX_DISPLAY_BUSY) shown = NULL;
}

static void capture_stop(void) {                     /* the first two steps of the stock sensor switch: 0x02049590, 0x0204959c -> 0x02033d84 */
    cap_gate_on();                                   /* so that the registers can be reached; the gate is on in the stock firmware at this point */
    cap_disable();
    cap_scaled_off();
    armed = pending = -1;
}

/* The block's registers are only read with its clock gate on (0x8840 bit 27 clear), as the stock firmware and the SDK do. */
static int capture_clocked(void) { return !(apx_spr_read(0x8840) & 0x08000000u); }
static void log_capture_registers(const char *when) {
    uint32_t v[CAP_REGS];
    if (!capture_clocked()) { say("%s: capture block clock gate is off (8840=%08lx): its registers are not read", when, (unsigned long)apx_spr_read(0x8840)); return; }
    cap_snapshot(v);
    say("%s: b000=%08lx b004=%08lx b008=%08lx b00c=%08lx b014=%08lx b018=%08lx b01c=%08lx b030=%08lx b034=%08lx", when, (unsigned long)v[0], (unsigned long)v[1],
        (unsigned long)v[2], (unsigned long)v[3], (unsigned long)v[4], (unsigned long)v[5], (unsigned long)v[6], (unsigned long)v[7], (unsigned long)v[8]);
    say("%s: b060=%08lx b064=%08lx b068=%lx b180=%08lx b184=%08lx b188=%08lx 8840=%08lx 4800=%08lx", when, (unsigned long)v[9], (unsigned long)v[10],
        (unsigned long)v[11], (unsigned long)v[12], (unsigned long)v[13], (unsigned long)v[14], (unsigned long)v[15], (unsigned long)v[16]);
}

static void fail(const char *line1, const char *line2) {
    capture_stop();
    state = FAILED;
    say("S%u FAILED: %s %s. SHUTTER or M tries the other sensor.", sensor_index, line1, line2);
    screen_clear();
    screen_line(0, "PREVIEW %.16s", APX_BUILD_ID);
    screen_line(2, "SENSOR %u: NO PICTURE", sensor_index);
    screen_line(4, "%s", line1);
    screen_line(5, "%s", line2);
    screen_line(8, "SHUTTER/M: OTHER SENSOR");
    screen_line(9, "UP: REPORT TO THE LOG");
    screen_line(10, "POWER 3S: OFF");
    tint_v = 200; tint_u = 100;
    screen_show();
}

/* Start (or restart) the picture from one sensor, in the order of the stock sensor switch 0x02049570. No logging between the first
 * register write and the last: the stock sequence runs without interruption; everything is collected and reported at the end. */
static void sensor_start(unsigned index) {
    struct stk_phase first_stop;
    struct stk_id_read reads[STK_PROFILES];
    uint32_t sensor_after[STK_REGS];
    unsigned probed = 0, table_result = STK_SKIPPED, table_pairs = 0, orientation = STK_SKIPPED, effect = STK_SKIPPED;
    int match = -1, latched = -1;

    sensor_index = index;
    if (stk_printer_supply_high()) {
        /* The stock firmware only runs the sensor bus with the print head supply (PB6) low: the bus pins are the head's clock and data. */
        state = ABORTED;
        say("ABORT: PB6 (print head supply) reads high. Nothing on the sensor or capture side is written.");
        screen_clear();
        screen_line(0, "PREVIEW %.16s", APX_BUILD_ID);
        screen_line(3, "ABORT: PB6 HIGH");
        screen_line(4, "SENSORS NOT TOUCHED");
        screen_line(6, "POWER 3S: OFF");
        tint_v = 200; tint_u = 100;
        screen_show();
        return;
    }
    say("S%u: start (stock switch 0x02049570, select 0x0204%s)", index, index ? "90a0" : "9110");
    screen_clear();
    screen_line(0, "PREVIEW %.16s", APX_BUILD_ID);
    screen_line(2, "SENSOR %u: STARTING...", index);
    screen_show();

    capture_stop();                                           /* 0x02049590: 0x0202feb0(0); 0x0204959c: 0x020036f8(0) -> 0x02033d6c */
    stk_select(index);                                        /* 0x020495c4 -> 0x02049558 -> 0x02049048: powers down the sensor being left */
    stk_bus_setup(&first_stop);                               /*   0x0204917c..0x0204919c: 50 ms, DVP pins, MCLK 16 MHz, I2C 200 kHz */
    for (; probed < STK_PROFILES && match < 0; ++probed) {    /*   0x02049230..0x020493b4: the four profiles in order, until one answers its ID */
        const struct stk_id_read *r = &reads[probed];
        stk_id_read(&stk_profiles[probed], &reads[probed]);
        if (r->address_w.result == STK_ACK && r->address_r.result == STK_ACK && r->data.result != STK_TIMEOUT && r->data.result != STK_SKIPPED &&
            r->value == stk_profiles[probed].id) match = (int)probed;
    }
    if (match >= 0 && stk_profiles[match].id == 0x39) {
        table_pairs = stk_program_id39(&table_result);        /*   0x020493f4..0x020494bc: selector 0, MCLK 24 MHz, the register table */
        if (table_result == STK_ACK) {
            stk_mclk_id39();                                  /* 0x020495d8: 0x02032cd0(config word 1) once more */
            stk_dvp_pins();                                   /* 0x020495f0: 0x0203a528 -> 0x0203a560: 0x0202f3fc -> 0x0202f3a4 */
            cap_dvp_setup_id39();                             /*   the rest of 0x0203a528, then 0x020495f4: 0x0202f370 */
            frame_prepare(0); frame_prepare(1);
            latched = cap_scaled_start(frame[0], frame[0] + PITCH * H, W, H, PITCH);   /* 0x02049614: 0x02033f40 */
            orientation = stk_orientation_id39(index);        /* 0x0204962c: config +84 = 0x020496f4, with the sensor index */
            apx_delay_ms(400);                                /* 0x02049634: 0x0201f0a0(400) */
            cap_enable();                                     /* 0x0204963c: 0x0202feb0(1) */
            cap_disable();                                    /* 0x02049644: 0x02047e74(effect setting): 0x02047e90 */
            effect = stk_effect_none_id39();                  /*   0x02048cd4..0x02048d44, 0x02048f94: "no effect" */
            cap_enable();                                     /*   0x02048fa4 */
            armed = 0; armed_since = started_at = apx_ticks();
        }
    }
    stk_snapshot(sensor_after);

    say("S%u: first STOP %s st=%02x; 8868=%08lx 8348=%08lx 884c=%08lx 9090=%lx 800c=%04lx 804c=%04lx", index, result_names[first_stop.result & 3u], first_stop.status,
        (unsigned long)sensor_after[0], (unsigned long)sensor_after[1], (unsigned long)sensor_after[4], (unsigned long)sensor_after[5],
        (unsigned long)sensor_after[10], (unsigned long)sensor_after[11]);
    for (unsigned n = 0; n < probed; ++n) {
        const struct stk_profile *p = &stk_profiles[n];
        const struct stk_id_read *r = &reads[n];
        say("S%u id %02x @%02x reg %02x: addrW %s reg %s addrR %s data %s(%02x) -> read %02x%s", index, p->id, p->write_address, p->id_register,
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
    say("S%u: table %u of %u pairs, last %s; latch %s; orientation %s; effect %s", index, table_pairs, stk_id39_pairs(), result_names[table_result & 3u],
        latched < 0 ? "-" : latched ? "cleared" : "STILL SET after 60 ms (as expected with capture off)", result_names[orientation & 3u], result_names[effect & 3u]);
    if (table_result != STK_ACK) {
        char where[24]; snprintf(where, sizeof where, "AT PAIR %u: %s", table_pairs, result_names[table_result & 3u]);
        fail("REGISTER TABLE STOPPED", where);
        return;
    }
    if (orientation != STK_ACK || effect != STK_ACK) say("S%u: WARNING: a register write after the table was not acknowledged; going on", index);
    log_capture_registers("capture on");
    state = RUNNING;
    frames = 0; fps_window_start = apx_ticks(); fps_window_frames = 0; fps_tenths = 0;
    screen_line(2, "SENSOR %u: ID 39 OK", index);
    screen_line(3, "WAITING FOR A FRAME...");
    screen_show();
}

static void take_snapshot(unsigned n) {
    preview_snapshot.sequence |= 1u;
    memcpy(snapshot_frame, frame[n], FRAME_BYTES);
    preview_snapshot.sensor = sensor_index; preview_snapshot.frame_number = frames; preview_snapshot.ticks = apx_ticks();
    preview_snapshot.data = (uint32_t)(uintptr_t)snapshot_frame;
    preview_snapshot.sequence += 1u;
    printf("S%u: frame %lu kept for fetch_frame.py (copy %lu)\n", sensor_index, (unsigned long)frames, (unsigned long)(preview_snapshot.sequence / 2u));
}

/* Times in ticks of 1/32768 s (30.5 us). */
static void screen_status_line(void) {
    struct apx_display_te_info te;
    apx_display_get_te_info(&te);
    printf("screen: TE sync %s, %lu frames started at a TE event, %lu without, TE period %lu ticks, last wait %lu, longest %lu; last frame: turn %lu, "
           "window to end of transfer %lu\n", te.enabled ? "on" : "OFF", (unsigned long)te.synced, (unsigned long)te.timeouts, (unsigned long)te.period_ticks,
           (unsigned long)te.last_wait_ticks, (unsigned long)te.max_wait_ticks, (unsigned long)turn_ticks, (unsigned long)apx_display_last_transfer_ticks());
}
static void status_line(void) {
    if (!capture_clocked()) { printf("S%u: state %u, capture block not clocked\n", sensor_index, state); return; }
    printf("S%u: state %u, %lu frames (%lu since start), %lu.%lu fps, %lu late re-arms, %lu error events (last %08lx), b00c=%08lx b018=%08lx\n", sensor_index, state,
           (unsigned long)frames, (unsigned long)frames_total, (unsigned long)(fps_tenths / 10u), (unsigned long)(fps_tenths % 10u), (unsigned long)late_arms,
           (unsigned long)capture_errors, (unsigned long)last_error_status, (unsigned long)cap_status(), (unsigned long)apx_spr_read(0xb018));
    screen_status_line();
}

static void preview_poll(void) {
    if (state != RUNNING) return;
    display_release();
    if (armed >= 0) {
        const uint32_t status = cap_status();
        if (status & CAP_STATUS_ERRORS) {                     /* stock 0x0202f0c8: the handler's error branch */
            ++capture_errors; last_error_status = status;
            cap_recover(status);
            cap_ack(status & CAP_STATUS_ERRORS);
            if (capture_errors <= 4) printf("S%u: capture error event, b00c=%08lx\n", sensor_index, (unsigned long)status);
        }
        /* SDK: camera.c apx_camera_poll: complete when the event is there and the hardware has cleared the one-shot enable. */
        if ((status & CAP_STATUS_SCALED_DONE) && !cap_armed()) {
            const unsigned done = (unsigned)armed, other = done ^ 1u;
            cap_ack(status & ~CAP_STATUS_ERRORS);
            /* First of all the next frame: it has to be armed before the sensor starts it (SDK research/camera-controls.md: about 1.3 ms). */
            if (frame_free(other)) { cap_rearm(frame[other], frame[other] + PITCH * H); armed = (int)other; armed_since = apx_ticks(); }
            else { armed = -1; ++late_arms; }
            (void)apx_dma_invalidate(frame[done], FRAME_BYTES);
            ++frames; ++frames_total; ++fps_window_frames;
            if (snapshot_wanted || frames == SNAPSHOT_AUTO_FRAME) { snapshot_wanted = 0; take_snapshot(done); }
            if (frames == 1) printf("S%u: first frame, %lu ms after capture on\n", sensor_index, (unsigned long)((apx_ticks() - started_at) * 1000u / TICKS_PER_S));
            if (frames == 30 || frames == 300 || frames == 3000) status_line();
            char line[64];                                    /* draw_text stops at the right edge */
            struct apx_display_te_info te;
            apx_display_get_te_info(&te);
            snprintf(line, sizeof line, "S%u #%lu %lu.%luFPS%s%s", sensor_index, (unsigned long)frames, (unsigned long)(fps_tenths / 10u), (unsigned long)(fps_tenths % 10u),
                     te.enabled ? " TE" : " NOTE", capture_errors ? " ERR" : "");
            draw_text(frame[done], 4, 2, line, 1);
            pending = (int)done;
        }
    }
    /* Once turned into panel_frame the capture buffer is free again: clean and invalidate it for the capture DMA, as before every start. */
    if (pending >= 0 && !shown && !display_send(frame[pending])) { frame_prepare((unsigned)pending); pending = -1; }
    if (armed < 0) {                                          /* the other buffer was still on its way to the screen: arm as soon as one is free */
        for (unsigned n = 0; n < 2 && armed < 0; ++n)
            if (frame_free(n)) { cap_rearm(frame[n], frame[n] + PITCH * H); armed = (int)n; armed_since = apx_ticks(); }
    }
    const uint32_t now = apx_ticks();
    if (now - fps_window_start >= TICKS_PER_S) {
        fps_tenths = (uint32_t)((uint64_t)fps_window_frames * 10u * TICKS_PER_S / (now - fps_window_start));
        fps_window_start = now; fps_window_frames = 0;
    }
    if (armed >= 0 && now - armed_since >= FRAME_TIMEOUT_TICKS) {
        if (restarts < AUTO_RESTARTS) say("S%u: NO FRAME for 1 s after %lu frames (automatic restart %u of %u)", sensor_index, (unsigned long)frames, restarts + 1u, AUTO_RESTARTS);
        else say("S%u: NO FRAME for 1 s after %lu frames, %u restarts used: giving up", sensor_index, (unsigned long)frames, AUTO_RESTARTS);
        log_capture_registers("no frame");
        if (restarts < AUTO_RESTARTS) {
            /* NOT STOCK: the effect writes leave the sensor on register page 1, and a restart of the same sensor does not go through
             * its power-down, so the ID read (register 01, no page write in the stock probe) would be made on page 1. Select page 0
             * first, with the same pair the table itself contains (fd 00), on the sensor that has already answered ID 39. */
            ++restarts;
            if (!stk_printer_supply_high()) say("S%u: page 0 before the restart: %s", sensor_index, result_names[stk_reg_write(0x42, 0xfd, 0x00) & 3u]);
            sensor_start(sensor_index);
        }
        else {
            char values[COLS + 1]; snprintf(values, sizeof values, "B00C=%08lX", (unsigned long)cap_status());
            fail("SENSOR SENDS NO FRAMES", values);
        }
    }
}

int main(void) {
    if (!apx_uart_init(115200, APX_UART_NO_PIN, -1)) apx_uart_console_enable(1);
    printf("PREVIEW: main\n"); flush_uart();
    apx_usb_init();
    printf("PREVIEW: usb up\n"); flush_uart();
    apx_buttons_init();
    apx_display_init();
    for (uint32_t end = apx_ticks() + 3u * TICKS_PER_S; apx_display_status() != APX_DISPLAY_READY;) {     /* the panel needs about 0.5 s */
        poll();
        if (apx_display_status() == APX_DISPLAY_ERROR) { printf("display init failed\n"); break; }
        if (apx_deadline_expired(end)) { printf("display init timed out\n"); break; }
    }
    printf("PREVIEW: display %s\n", apx_display_status() == APX_DISPLAY_READY ? "ready" : "NOT ready"); flush_uart();
    /* The panel's own line order (MADCTL 00, as the stock panel table) and every frame started at the TE event. */
    const int rotation_set = apx_display_set_rotation(APX_DISPLAY_ROTATE_0), te_set = apx_display_set_te_sync(1);

    {
        uint32_t entry[STK_REGS];
        stk_snapshot(entry);
        say("preview build %s: entry 8868=%08lx 8348=%08lx 8850=%08lx 884c=%08lx 800c=%04lx 804c=%04lx PB level %04lx dir %04lx", APX_BUILD_ID, (unsigned long)entry[0],
            (unsigned long)entry[1], (unsigned long)entry[2], (unsigned long)entry[4], (unsigned long)entry[10], (unsigned long)entry[11], (unsigned long)entry[19],
            (unsigned long)entry[20]);
        say("frame buffers %08lx %08lx, %u bytes each; copy for fetch_frame.py at %08lx", (unsigned long)(uintptr_t)frame[0], (unsigned long)(uintptr_t)frame[1],
            (unsigned)FRAME_BYTES, (unsigned long)(uintptr_t)snapshot_frame);
        if (!stk_printer_supply_high()) log_capture_registers("entry");      /* reads only (the block's registers as the stock firmware left them) */
        struct apx_display_te_info te;
        apx_display_get_te_info(&te);
        say("screen: panel order %s, TE sync %s, TE period %lu ticks of 1/32768 s%s", rotation_set ? "NOT SET" : "set", te_set ? "NOT SET" : "on",
            (unsigned long)te.period_ticks, te.period_ticks ? "" : " (NO TE EVENT SEEN: frames will go out unsynchronised)");
    }
    restarts = 0;
    sensor_start(0);

    /* POWER held 3 s powers off (the key that started us must be released first). */
    uint32_t power_since = 0, last_state = 0;
    unsigned armed_power = 0, holding = 0;
    for (;;) {
        poll();
        preview_poll();
        struct apx_buttons_info keys;
        apx_buttons_get_info(&keys);
        const int power = (keys.state & APX_BUTTON_POWER) != 0;
        if (!power) { armed_power = 1; holding = 0; }
        else if (armed_power) {
            if (!holding) { holding = 1; power_since = ms_now(); }
            else if (ms_now() - power_since >= POWER_OFF_MS) {
                printf("power off requested\n");
                (void)apx_power_off();          /* stops the capture (apx_camera_shutdown), waits for the key to be released, cuts the power; returns only on failure */
                holding = 0; armed_power = 0;
            }
        }
        const uint32_t pressed = keys.state & ~last_state;
        last_state = keys.state;
        if (pressed & (APX_BUTTON_SHUTTER | APX_BUTTON_MODE)) {
            restarts = 0; sensor_start(state == ABORTED ? sensor_index : sensor_index ^ 1u);     /* PB6 is read again first */
        } else if (pressed & APX_BUTTON_EXIT) {              /* BACK */
            if (state == RUNNING) { snapshot_wanted = 1; printf("BACK: the next frame will be kept for fetch_frame.py\n"); }
        } else if (pressed & APX_BUTTON_UP) print_report_again();
        else if (pressed & APX_BUTTON_DOWN) status_line();
    }
}
