/* cputests: a small engine for characterising the CPU of the Vision Print Camera 211646. By itself it does nothing but wait: run.py writes a
 * list of jobs (each a few instructions, with arguments) into RAM over the debug link and reads the results back.
 *   timed job:   the code is called once to warm up, then N times between two readings of timer 3; least and most are kept
 *   guarded job: called once with our own handlers on the CPU's exception vectors; registers, flags and any exception are kept
 *
 * Printer: stops before anything else if the head supply PB6 reads high; else PA9 (strobe) is driven low with printer1's code. PB6 is
 * never written. No flash, card, sensor or printer driver is linked. Interrupts stay masked throughout. Timer 3 is used.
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
#include <appotech/watchdog.h>

#include "../irqtests/printer_stock.h"
#include "engine.h"

#define POWER_OFF_MS 3000u
#define JOBS   ((volatile uint32_t *)0x02000000u)   /* 'JOBS', trigger, number of jobs, 0; then the jobs */
#define JOBS_END 0x02040000u
#define RESULTS ((volatile uint32_t *)0x02040000u)  /* 64 words each */
#define RESULT_WORDS 64u
#define MAX_JOBS 1024u
#define ORDER  ((uint16_t *)0x02080000u)
#define WORK_START 0x020a0000u                      /* jobs may use 0x020a0000..0x0217ffef for data and code */
#define WORK_END 0x0217fff0u
#define GO 0x21214f47u
#define DONE 0x454e4f44u
enum { J_KIND, J_REPEAT, J_FLAGS, J_NCODE, J_CODE, J_ARGS, J_SR = J_ARGS + 6, J_PRESCALE, J_MODE, J_SKIP, J_PREP, J_P0, J_P1, J_P2, J_P3, J_HEADER };
enum { TIMED = 1, GUARDED = 2 };
enum { F_SCREEN = 1, F_DROP_EACH = 2 };
enum { P_NONE, P_DROP, P_RING, P_JUMPS };
#define VAR(address) (*(volatile uint32_t *)(uintptr_t)(address))
extern void eng_time(uint32_t code, const volatile uint32_t *args), eng_guard(uint32_t code, const volatile uint32_t *args, uint32_t flags);
extern void eng_exception(void), eng_drop_icache(void), eng_toggle_icache(void);

static void poll(void) { apx_debug_poll(); apx_buttons_poll(); apx_display_poll(); apx_maintenance(); }
static uint32_t ms_now(void) { const uint32_t t = apx_ticks(); return (t >> 12) * 125u + (((t & 4095u) * 125u) >> 12); }
static void flush_uart(void) {
    for (unsigned i = 0; i < 200000; i++) {
        struct apx_uart_info u;
        apx_uart_get_info(&u);
        if (!u.tx_queued) break;
        apx_uart_poll(); apx_maintenance();
    }
}
/* POWER held 3 s: screen dark at once, the camera itself goes off when the key is let go (apx_power_off waits for that). */
static void keys(void) {
    static uint32_t since;
    static unsigned armed, holding;
    struct apx_buttons_info k;
    apx_buttons_get_info(&k);
    if (!(k.state & APX_BUTTON_POWER)) { armed = 1; holding = 0; }
    else if (armed && !holding) { holding = 1; since = ms_now(); }
    else if (armed && ms_now() - since >= POWER_OFF_MS) {
        printf("power off requested\n");
        apx_display_backlight(0);
        (void)apx_power_off();                          /* returns only on failure */
        apx_display_backlight(1);
        armed = holding = 0;
    }
}

/* ------------------------------------------------------------------ old code out of the instruction cache
 * 64 KB of l.nop and a return: running it replaces what the cache holds, whatever the control register does. */
#define SWEEP_WORDS 16384u
static uint32_t sweep[SWEEP_WORDS + 8u] __attribute__((section(".screen_buffer"), aligned(32)));
static void sweep_make(void) {
    for (unsigned i = 0; i < SWEEP_WORDS; ++i) sweep[i] = 0x15000000u;
    sweep[SWEEP_WORDS] = 0x44004800u;                   /* l.jr r9 */
    for (unsigned i = 1; i < 8; ++i) sweep[SWEEP_WORDS + i] = 0x15000000u;
    apx_cache_flush_range(sweep, sweep + SWEEP_WORDS + 8u);
}
static void sweep_run(void) { ((void (*)(void))(uintptr_t)sweep)(); }
/* Which way makes the CPU see new code at an address it has just run? Bit i set = round i still ran the old code. */
static void no_drop(void) { }
static void icache_compare(void) {
    static const struct { const char *name; void (*drop)(void); } way[] = {
        {"nothing", no_drop}, {"off and on", eng_toggle_icache}, {"off, 2008, on", eng_drop_icache}, {"64K of other code", sweep_run}};
    volatile uint32_t *code = (volatile uint32_t *)WORK_START;
    for (unsigned w = 0; w < sizeof way / sizeof way[0]; ++w) {
        uint32_t stale = 0;
        for (uint32_t i = 0; i < 16; ++i) {
            code[0] = 0xa9600000u | (w << 8) | i;       /* l.ori r11,r0,value */
            code[1] = 0x44004800u; code[2] = code[3] = 0x15000000u;
            apx_cache_flush_range((void *)(uintptr_t)WORK_START, (void *)(uintptr_t)(WORK_START + 16u));
            if (i) way[w].drop(); else { sweep_run(); eng_drop_icache(); }
            if (((uint32_t (*)(void))(uintptr_t)WORK_START)() != ((w << 8) | i)) stale |= 1u << i;
        }
        printf("new code seen after %s: %s (%04lx)\n", way[w].name, stale ? "NO" : "yes", (unsigned long)stale);
        apx_maintenance();
    }
}

/* ------------------------------------------------------------------ text screen: 26 x 15 characters, as ../irqtests */
#define W 320u
#define H 240u
#define COLS 26u
#define ROWS 15u
static uint8_t plane_y[W * H]       __attribute__((section(".screen_buffer"), aligned(32)));
static uint8_t plane_vu[W * H / 2u] __attribute__((section(".screen_buffer"), aligned(32)));
static char text[ROWS][COLS + 1];
static const uint8_t font[59][5] = {
#include "../irqtests/font.inc"
};
static void screen_line(unsigned row, const char *format, ...) __attribute__((format(printf, 2, 3)));
static void screen_line(unsigned row, const char *format, ...) {
    va_list args; va_start(args, format);
    vsnprintf(text[row], sizeof text[row], format, args);
    va_end(args);
}
static void display_idle(void) { for (uint32_t end = apx_ticks() + 16384u; apx_display_status() == APX_DISPLAY_BUSY && !apx_deadline_expired(end);) poll(); }
static void screen_show(void) {
    display_idle();
    if (apx_display_status() != APX_DISPLAY_READY) return;
    memset(plane_y, 0x10, sizeof plane_y);
    memset(plane_vu, 128, sizeof plane_vu);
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

/* ------------------------------------------------------------------ vectors, only ours while a guarded job runs */
static volatile uint32_t *low_word(uint32_t address) { __asm__("" : "+r"(address)); return (volatile uint32_t *)(uintptr_t)address; }
static const uint8_t slots[] = {0x20, 0x30, 0x40, 0x50, 0x60, 0x70, 0x80, 0x90, 0xa0, 0xb0, 0xc0, 0xd0, 0xe0};
static uint32_t slot_saved[sizeof slots][4], sr_saved, base_saved;
#define SR_VECTORS_LOW 0x4000u      /* measured by ../irqtests: set = vectors at SPR 0x50, clear = the BootROM's */
static void vectors_install(void) {
    for (unsigned i = 0; i < sizeof slots; ++i) {
        volatile uint32_t *slot = low_word(slots[i]);
        for (unsigned k = 0; k < 4; ++k) slot_saved[i][k] = slot[k];
        slot[0] = 0xd4001800u | (((SEEN + 12u) & 0xf800u) << 10) | ((SEEN + 12u) & 0x7ffu);                      /* l.sw SEEN+12(r0),r3 */
        slot[1] = 0xa8600000u | slots[i];                                                                        /* l.ori r3,r0,vector */
        slot[2] = (((uint32_t)(uintptr_t)eng_exception - (slots[i] + 8u)) >> 2) & 0x03ffffffu;                   /* l.j eng_exception */
        slot[3] = 0x15000000u;
    }
    eng_drop_icache();
    base_saved = apx_spr_read(0x50); sr_saved = apx_spr_read(0x18);
    apx_spr_write(0x50, 0);
    apx_spr_write(0x18, sr_saved | SR_VECTORS_LOW);
}
static void vectors_restore(void) {
    apx_spr_write(0x18, sr_saved);
    apx_spr_write(0x50, base_saved);
    for (unsigned i = 0; i < sizeof slots; ++i) for (unsigned k = 0; k < 4; ++k) low_word(slots[i])[k] = slot_saved[i][k];
    eng_drop_icache();
}

/* ------------------------------------------------------------------ preparations */
static int in_work(uint32_t address, uint32_t length) {
    return (address >= WORK_START && address < WORK_END && length <= WORK_END - address) || (address >= SRAM_CODE && address < 0x3d00u && length <= 0x3d00u - address);
}
static void make_order(unsigned count, uint32_t seed) {
    for (unsigned i = 0; i < count; ++i) ORDER[i] = (uint16_t)i;
    if (!seed) return;
    for (unsigned i = count - 1; i; --i) {              /* one single cycle through all, first element left in place */
        seed = seed * 1103515245u + 12345u;
        const unsigned j = i > 1 ? 1u + (seed >> 8) % i : 1u;
        const uint16_t t = ORDER[i]; ORDER[i] = ORDER[j]; ORDER[j] = t;
    }
}
static int prepare(unsigned kind, uint32_t base, uint32_t count, uint32_t stride, uint32_t seed) {
    if (kind == P_NONE) return 1;
    if (kind == P_DROP) { if (!in_work(base, count)) return 0; apx_cache_flush_range((void *)(uintptr_t)base, (void *)(uintptr_t)(base + count)); return 1; }
    if (count < 1 || count > 65535u || !in_work(base, count * stride + 32u) || (base & 3u) || (stride & 3u)) return 0;
    make_order(count, seed);
    for (unsigned i = 0; i < count; ++i) {
        const uint32_t from = base + ORDER[i] * stride, next = base + ORDER[(i + 1u) % count] * stride;
        if (kind == P_RING) VAR(from) = next;
        else VAR(from) = (((i + 1u == count ? base + count * stride : next) - from) >> 2) & 0x03ffffffu;         /* l.j */
    }
    if (kind == P_JUMPS) {                              /* the end of the chain: r3 rounds, then back to the caller */
        const uint32_t end = base + count * stride;
        VAR(end) = 0x9c63ffffu;                         /* l.addi r3,r3,-1 */
        VAR(end + 4) = 0xbc230000u;                     /* l.sfnei r3,0 */
        VAR(end + 8) = 0x10000000u | (((base - (end + 8)) >> 2) & 0x03ffffffu);                                  /* l.bf base */
        VAR(end + 12) = 0x44004800u;                    /* l.jr r9 */
        VAR(end + 16) = 0x15000000u;
        if (base >= WORK_START) apx_cache_flush_range((void *)(uintptr_t)base, (void *)(uintptr_t)(end + 32));
        eng_drop_icache();
    }
    return 1;
}

/* ------------------------------------------------------------------ jobs */
static void timer3(unsigned prescale) { apx_spr_write(0x9830, prescale << 11 | 9u); apx_spr_write(0x9838, 0xffffu); apx_spr_write(0x9834, 0); }   /* stock order */
static uint32_t timed(uint32_t code, const volatile uint32_t *args, unsigned prescale, uint32_t *ticks) {
    const uint32_t start = apx_ticks();
    eng_time(code, args);
    *ticks = apx_ticks() - start;
    const uint32_t fine = (VAR(G_T1) - VAR(G_T0)) & 0xffffu;
    /* the 32768 Hz clock says how many times the 16-bit count went round (144 MHz assumed; the result keeps the ticks as well) */
    const uint32_t coarse = (uint32_t)(((uint64_t)*ticks * (144000000u >> prescale)) >> 15);
    const uint32_t rounds = coarse > fine ? (coarse - fine + 32768u) >> 16 : 0;
    return fine + (rounds << 16);
}
static void run_job(const volatile uint32_t *j, volatile uint32_t *r) {
    for (unsigned i = 0; i < RESULT_WORDS; ++i) r[i] = 0;
    r[0] = 0xffffffffu;                                 /* stays so if the camera stops here */
    const uint32_t code = j[J_CODE], n = j[J_NCODE];
    if ((n && !in_work(code, n * 4u)) || (!n && j[J_PREP] != P_JUMPS)) { r[0] = 2; return; }
    if (!prepare(j[J_PREP], j[J_P0], j[J_P1], j[J_P2], j[J_P3])) { r[0] = 3; return; }
    for (unsigned i = 0; i < n; ++i) VAR(code + 4u * i) = j[J_HEADER + i];
    if (n && code >= WORK_START) apx_cache_flush_range((void *)(uintptr_t)code, (void *)(uintptr_t)(code + 4u * n));
    sweep_run();
    eng_drop_icache();
    if (j[J_KIND] == TIMED) {
        uint32_t least = 0xffffffffu, most = 0, total = 0, ticks = 0, busy = 0;
        timer3(j[J_PRESCALE]);
        eng_time(code, j + J_ARGS);                     /* warm up */
        for (unsigned i = 0; i < j[J_REPEAT]; ++i) {
            uint32_t t;
            apx_maintenance();
            if (j[J_FLAGS] & F_DROP_EACH) (void)prepare(P_DROP, j[J_P0], j[J_P1], 0, 0);
            if (j[J_FLAGS] & F_SCREEN) {
                display_idle();
                (void)apx_display_blit_nv21(0, 0, W, H, plane_y, plane_vu, W);
                for (uint32_t end = apx_ticks() + 40u; !apx_deadline_expired(end);) apx_display_poll();          /* 1.2 ms: the transfer is under way */
                busy += apx_display_status() == APX_DISPLAY_BUSY;
            }
            const uint32_t count = timed(code, j + J_ARGS, j[J_PRESCALE], &t);
            if (j[J_FLAGS] & F_SCREEN) { apx_display_poll(); busy += apx_display_status() == APX_DISPLAY_BUSY; }
            if (count < least) least = count;
            if (count > most) most = count;
            total += count; ticks += t;
        }
        apx_spr_write(0x9830, 0);
        r[1] = least; r[2] = most; r[3] = total; r[4] = ticks; r[5] = busy;
    } else {
        VAR(G_MODE) = j[J_MODE]; VAR(G_SKIP) = j[J_SKIP];
        for (unsigned i = 0; i < 32; ++i) VAR(SEEN + 4u * i) = 0;
        VAR(G_S18) = VAR(G_S20) = VAR(G_S30) = VAR(G_S40) = 0;
        apx_watchdog_feed();
        vectors_install();
        eng_guard(code, j + J_ARGS, j[J_SR]);
        vectors_restore();
        apx_watchdog_feed();
        r[1] = VAR(G_VECTOR); r[2] = VAR(G_COUNT); r[3] = VAR(G_SR_IN); r[4] = VAR(G_SR_OUT);
        r[5] = VAR(G_S18); r[6] = VAR(G_S20); r[7] = VAR(G_S30); r[8] = VAR(G_S40);
        for (unsigned i = 0; i < 32; ++i) r[16 + i] = VAR(SEEN + 4u * i);
    }
    r[0] = 1;
}
static void run_all(void) {
    const uint32_t n = JOBS[2] > MAX_JOBS ? MAX_JOBS : JOBS[2];
    const volatile uint32_t *j = JOBS + 4;
    display_idle();
    for (uint32_t i = 0; i < n; ++i) {
        if ((uintptr_t)j >= JOBS_END - 4u * J_HEADER || j[J_NCODE] > 4096u || (uintptr_t)(j + J_HEADER + j[J_NCODE]) > JOBS_END) { printf("job %lu: bad list\n", (unsigned long)i); break; }
        run_job(j, RESULTS + i * RESULT_WORDS);
        JOBS[3] = i + 1u;
        j += J_HEADER + j[J_NCODE];
        apx_maintenance();
    }
}

int main(void) {
    apx_spr_write(0x18, apx_spr_read(0x18) & ~6u);      /* both interrupt enables off */
    apx_spr_write(0x4800, 0);
    const int supply = pst_supply_high();
    if (!supply) pst_strobe_low();                      /* PA9 low before anything else is started */
    if (!apx_uart_init(115200, APX_UART_NO_PIN, -1)) apx_uart_console_enable(1);
    apx_usb_init();
    apx_buttons_init();
    apx_display_init();
    for (uint32_t end = apx_ticks() + 3u * 32768u; apx_display_status() != APX_DISPLAY_READY && !apx_deadline_expired(end);) {
        poll();
        if (apx_display_status() == APX_DISPLAY_ERROR) break;
    }
    printf("cputests build %s, strobe PA9 %s, supply PB6 %s\n", APX_BUILD_ID, pst_strobe_reads_high() ? "HIGH" : "low", supply ? "HIGH" : "low");
    printf("as found: 18 %08lx, 50 %08lx, 1800 %08lx 1808 %08lx, 2000 %08lx 2008 %08lx\n", (unsigned long)apx_spr_read(0x18), (unsigned long)apx_spr_read(0x50),
        (unsigned long)apx_spr_read(0x1800), (unsigned long)apx_spr_read(0x1808), (unsigned long)apx_spr_read(0x2000), (unsigned long)apx_spr_read(0x2008));
    screen_line(0, "CPUTESTS %.14s", APX_BUILD_ID);
    screen_line(2, supply ? "ABORT: PB6 HIGH" : "WAITING FOR THE COMPUTER");
    screen_line(14, "POWER 3S = OFF");
    screen_show();
    if (supply) for (;;) { poll(); keys(); }

    sweep_make(); icache_compare(); flush_uart();

    JOBS[1] = 0;                    /* the list is written while the program runs: over USB, or by the emulator's --ram-at */
    for (unsigned lists = 0;;) {
        poll(); keys();
        if (JOBS[0] != 0x53424f4au || JOBS[1] != GO) continue;
        JOBS[3] = 0;
        run_all();
        JOBS[1] = DONE;
        printf("list %u: %lu of %lu jobs\n", ++lists, (unsigned long)JOBS[3], (unsigned long)JOBS[2]); flush_uart();
        screen_line(4, "LISTS DONE: %u", lists);
        screen_show();
    }
}
