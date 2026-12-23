/* irqtests: the interrupt tests I1, I2 and I4 to I8 of ../CAMERA-TESTS.md in one RAM image for the Vision Print Camera 211646.
 *
 *   by itself, in this order: I1 (interrupt controller as found), I2 (SPR 0x18 around a compare), I4 (timer interrupt, vector 0x50),
 *   I5 (vector 0x80), I7 (two lines pending, nesting), I8 (latency, with the screen's DMA running);
 *   on SHUTTER only, because a register the chip lacks stops the CPU until the watchdog restarts the camera: SPR 0x11 (the rest of
 *   I2) and I6 (shadow and configuration registers), one at a time, each named on the log and the screen before it is read.
 *
 * Printer: stops before anything else if the head supply PB6 reads high; else PA9 (strobe) is driven low with printer1's code. PB6 is
 * never written. No flash, card, sensor or printer driver is linked. Timers 2 and 3 are used (timer 0 is the SDK's clock).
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

#include "../printer1/printer_stock.h"
#include "irq.h"

#define POWER_OFF_MS 3000u
#define VAR(address) (*(volatile uint32_t *)(uintptr_t)(address))
extern void irt_entry50(void), irt_entry80(void), irt_common50(void), irt_fast50(void), irt_after(void);
extern void irt_sled_nop(void), irt_sled_count(void), irt_wait_in_handler(void);
extern void irt_run(uint32_t *scratch), irt_flags(uint32_t out[2]), irt_drop_icache(void);
extern uint32_t irt_read(uint32_t spr);
volatile uint32_t irt_records[RECORDS][RECORD_WORDS];
extern uint32_t apx_boot_context[6];                    /* startup.S: word 3 = SPR 0x18 before the SDK clears its bit 1 */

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
/* POWER held 3 s: screen dark at once, the camera itself goes off when the key is let go (apx_power_off waits for that). */
static void wait_ms(uint32_t ms) {
    static uint32_t since;
    static unsigned armed, holding;
    const uint32_t end = ms_now() + ms;
    do {
        poll();
        struct apx_buttons_info keys;
        apx_buttons_get_info(&keys);
        if (!(keys.state & APX_BUTTON_POWER)) { armed = 1; holding = 0; }
        else if (armed && !holding) { holding = 1; since = ms_now(); }
        else if (armed && ms_now() - since >= POWER_OFF_MS) {
            printf("power off requested\n");
            apx_display_backlight(0);
            (void)apx_power_off();                      /* returns only on failure */
            apx_display_backlight(1);
            armed = holding = 0;
        }
    } while ((int32_t)(ms_now() - end) < 0);
}

/* ------------------------------------------------------------------ report: printed as it is made, and kept in pages that fit the SDK's
 * 4096-byte log ring, to be printed again with M */
#define PAGES 4u
static char page[PAGES][3500];
static unsigned page_length[PAGES], page_now;
static void say(const char *format, ...) __attribute__((format(printf, 1, 2)));
static void say(const char *format, ...) {
    char line[260];
    va_list args; va_start(args, format);
    int n = vsnprintf(line, sizeof line, format, args);
    va_end(args);
    if (n < 0) return;
    if ((unsigned)n >= sizeof line) n = sizeof line - 1;
    printf("%s\n", line); flush_uart();
    if (page_length[page_now] + (unsigned)n + 1 >= sizeof page[0]) { if (page_now + 1 == PAGES) return; ++page_now; }
    memcpy(page[page_now] + page_length[page_now], line, (unsigned)n);
    page_length[page_now] += (unsigned)n;
    page[page_now][page_length[page_now]++] = '\n';
}
static void print_page(unsigned p) {
    printf("---- irqtests, page %u of %u ----\n", p + 1u, page_now + 1u);
    for (unsigned i = 0; i < page_length[p];) {
        unsigned n = 0;
        while (i + n < page_length[p] && page[p][i + n] != '\n') ++n;
        printf("%.*s\n", (int)n, page[p] + i);
        flush_uart(); poll();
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
#include "../printer1/font.inc"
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

/* ------------------------------------------------------------------ vectors */
/* a word of page zero, whose address the compiler must not see (it takes such addresses for null pointers) */
static volatile uint32_t *low_word(uint32_t address) { __asm__("" : "+r"(address)); return (volatile uint32_t *)(uintptr_t)address; }
static uint32_t saved_slot[2], found_18, found_4800, found_4804, found_480c;
/* Where the vectors are, as the stock bootstrap sets it (flash 0x960..0x988, SRAM 0x760..0x788): base SPR 0x50 = 0, then bit 14 of 0x18.
 * The loader leaves bit 14 clear (0x18 read 00008082), and the first version of this image, which did not know, stopped the camera at its
 * first interrupt. The stock firmware clears the bit again before it starts the loader (0x020417ec); so does vectors_restore. */
#define SR_VECTORS_LOW 0x4000u
static void vectors_install(void) {
    volatile uint32_t *slot50 = low_word(0x50), *slot80 = low_word(0x80);
    saved_slot[0] = *slot50; saved_slot[1] = *slot80;
    *slot50 = (((uint32_t)(uintptr_t)irt_entry50 - 0x50u) >> 2) & 0x03ffffffu;     /* l.j, opcode 0 */
    *slot80 = (((uint32_t)(uintptr_t)irt_entry80 - 0x80u) >> 2) & 0x03ffffffu;
    irt_drop_icache();                                                             /* the stock slots may be cached */
    apx_spr_write(0x50, 0);
    apx_spr_write(0x18, apx_spr_read(0x18) | SR_VECTORS_LOW);
}
static void vectors_restore(void) {
    apx_spr_write(0x4800, 0);
    if (!(found_18 & SR_VECTORS_LOW)) apx_spr_write(0x18, apx_spr_read(0x18) & ~SR_VECTORS_LOW);
    apx_spr_write(0x4804, found_4804);
    *low_word(0x50) = saved_slot[0]; *low_word(0x80) = saved_slot[1];
    irt_drop_icache();
}

/* ------------------------------------------------------------------ one run */
struct run { const char *name; uint8_t lines, to50, enable, nest, mode, flags; };
struct result { unsigned taken, escaped, vector[RECORDS], line[RECORDS], nested[RECORDS]; uint32_t kept; int epcr_ok, exact, registers_in, registers_out, flags_ok, bits_back; };
static uint32_t scratch[512] __attribute__((aligned(16)));
static const char *where(uint32_t pc, unsigned count_sled, unsigned *offset) {
    const uint32_t sled = (uint32_t)(uintptr_t)(count_sled ? irt_sled_count : irt_sled_nop), handler = (uint32_t)(uintptr_t)irt_wait_in_handler;
    const uint32_t code = (uint32_t)(uintptr_t)irt_entry50;
    if (pc >= sled && pc <= sled + 4u * SLED) { *offset = (pc - sled) >> 2; return "wait"; }
    if (pc >= handler && pc <= handler + 4u * 2048u) { *offset = (pc - handler) >> 2; return "handler"; }
    if (pc >= code && pc < code + 0x4000u) { *offset = (pc - code) >> 2; return "stub"; }
    *offset = 0; return "elsewhere";
}
static struct result run(const struct run *t) {
    struct result r;
    memset(&r, 0, sizeof r);
    printf("%s: starting\n", t->name); flush_uart();
    wait_ms(200);                                       /* the log is read over USB meanwhile: if this run stops the camera, its name is out */
    for (uint32_t end = apx_ticks() + 16384u; apx_display_status() == APX_DISPLAY_BUSY && !apx_deadline_expired(end);) poll();
    for (unsigned i = 0; i < 512; ++i) scratch[i] = 0xc0de0000u | i;
    memset((void *)(uintptr_t)irt_records, 0, sizeof irt_records);
    VAR(V_HOOK50) = (uint32_t)(uintptr_t)irt_common50;
    VAR(V_COUNT) = VAR(V_DEPTH) = VAR(V_CURRENT) = VAR(V_ESCAPED) = 0;
    VAR(V_MODE) = t->mode; VAR(V_NEST) = t->nest; VAR(V_ENABLE) = t->enable | (t->flags & 3u) << 9; VAR(V_FLAGS) = t->flags;
    VAR(V_LINES) = t->lines;
    VAR(V_PERIOD2) = t->lines & 4u ? 699u : 0;          /* 39 us */
    VAR(V_PERIOD3) = t->lines & 8u ? (t->lines & 4u ? 799u : 899u) : 0;    /* 44 or 50 us: in I7g and I7h timer 3 expires while timer 2's handler waits */
    apx_spr_write(0x4804, (found_4804 & ~0xcu) | (~t->to50 & 0xcu));     /* bit clear = vector 0x50 (I1 on the camera) */
    apx_watchdog_feed();
    irt_run(scratch);
    apx_watchdog_feed();

    const unsigned count_sled = (t->mode & MODE_COUNT) != 0, count = VAR(V_COUNT);
    r.taken = count > RECORDS ? RECORDS : count; r.escaped = VAR(V_ESCAPED);
    uint32_t in = 0, out = 0;
    unsigned touched = 0;
    for (unsigned n = 1; n < 32; ++n) {
        const uint32_t before = VAR(BEFORE + 4u * n), after = VAR(AFTER + 4u * n);
        if (n == 29) continue;                          /* the wait itself ends by changing r29 */
        if (after != before + (n == 10 && count_sled ? SLED : 0u)) out |= 1u << n;
        if (r.taken && !(n == 10 && count_sled) && irt_records[0][n] != before) in |= 1u << n;
    }
    for (unsigned i = 0; i < 512; ++i) touched += scratch[i] != (0xc0de0000u | i);
    r.kept = ~out & 0xdffffffeu;
    r.registers_in = r.taken && !in; r.registers_out = !out;
    r.flags_ok = VAR(V_AFTERF) == (t->flags & 1u) && VAR(V_AFTERC) == ((t->flags >> 1) & 1u);
    r.bits_back = (VAR(V_AFTER18) & 6u) == t->enable;
    say("%s: %s%u taken%s, pending before %08lx, regs changed: on entry %08lx after %08lx, F %u>%lu CY %u>%lu, 18 %08lx>%08lx, stack words %u", t->name,
        r.taken ? "" : "NOT TAKEN, ", r.taken, r.escaped ? " ESCAPED" : "", (unsigned long)VAR(V_PENDING), (unsigned long)in, (unsigned long)out,
        t->flags & 1u, (unsigned long)VAR(V_AFTERF), (t->flags >> 1) & 1u, (unsigned long)VAR(V_AFTERC),
        (unsigned long)(VAR(V_SR18) | VAR(V_ENABLE)), (unsigned long)VAR(V_AFTER18), touched);
    for (unsigned i = 0; i < r.taken; ++i) {
        volatile uint32_t *w = irt_records[i];
        unsigned offset;
        const char *place = where(w[W_EPCR], count_sled, &offset);
        r.nested[i] = place[0] == 'h' || place[0] == 's';     /* it interrupted a handler, or the start of one */
        r.vector[i] = w[W_VECTOR]; r.line[i] = w[W_LINE];
        if (!i) { r.epcr_ok = !strcmp(place, "wait"); r.exact = count_sled && r.epcr_ok && w[10] - VAR(BEFORE + 40u) == offset; }
        say(" #%u v%02lx line %lu depth %lu ret %08lx %s+%u 30 %08lx 18 %08lx>%08lx 480c %08lx>%08lx t3 %lu r1 %s r10 %08lx r31 %08lx", i + 1u,
            (unsigned long)w[W_VECTOR], (unsigned long)w[W_LINE], (unsigned long)w[W_DEPTH], (unsigned long)w[W_EPCR], place, offset, (unsigned long)w[W_ESR],
            (unsigned long)w[W_SR18], (unsigned long)w[W_18LATE], (unsigned long)w[W_NUMBER], (unsigned long)w[W_CLEARED],
            (unsigned long)(w[0] & 0xffffu), w[1] == VAR(BEFORE + 4u) ? "same" : "OTHER", (unsigned long)w[10], (unsigned long)w[31]);
    }
    return r;
}

/* ------------------------------------------------------------------ I4 and I5: one line, one vector */
#define COLOUR_BAD() do { tint_v = 200; tint_u = 100; } while (0)
struct verdict { int reached, epcr, flags, software_enough; uint32_t kept; };
static struct verdict one_vector(const char *test, unsigned to50, unsigned enable) {
    static const char *const suffix[4] = {"a flags set", "b spoiled", "c counting", "d both bits"};
    static const uint8_t modes[4] = {0, MODE_SPOIL | MODE_LEAVE_FLAGS, MODE_COUNT, 0}, flags[4] = {3, 0, 0, 3};
    struct result r[4];
    char name[32];
    const unsigned vector = to50 ? 0x50u : 0x80u;
    for (unsigned i = 0; i < 4; ++i) {
        snprintf(name, sizeof name, "%s%s", test, suffix[i]);
        const struct run t = {name, 8, to50 ? 8 : 0, i == 3 ? 6 : enable, 0, modes[i], flags[i]};
        r[i] = run(&t);
    }
    struct verdict v = {0};
    v.reached = r[0].taken == 1 && r[0].vector[0] == vector;
    v.epcr = v.reached && r[0].epcr_ok && r[2].taken == 1 && r[2].exact && r[2].registers_out;
    v.flags = v.reached && r[1].taken == 1 && r[0].flags_ok && r[1].flags_ok;   /* the handler left the opposite flags both times */
    v.kept = r[1].taken == 1 ? r[1].kept : 0;
    v.software_enough = v.reached && r[0].registers_in && r[0].registers_out;
    say("%s RESULT: vector %02x %s; with both enable bits: %s%02x; return address %s; flags %s by l.rfe; registers the hardware gives back %08lx (bit n = rn); entry registers %s; enable bits %s",
        test, vector, v.reached ? "reached" : "NOT reached", r[3].taken ? "vector " : "not taken, ", r[3].vector[0], v.epcr ? "exact" : "NOT exact",
        v.flags ? "restored" : "NOT restored", (unsigned long)v.kept, r[0].registers_in ? "are the program's" : "are OTHERS",
        r[0].bits_back ? "back after l.rfe" : "NOT back after l.rfe");
    return v;
}

/* ------------------------------------------------------------------ I7 */
static void order(char *text, size_t size, const struct result *r) {
    size_t n = 0;
    text[0] = 0;
    for (unsigned i = 0; i < r->taken && n + 12 < size; ++i)
        n += (size_t)snprintf(text + n, size - n, "%s%u@%02x%s", i ? " " : "", r->line[i], r->vector[i], r->nested[i] ? "n" : "");
    if (r->escaped) snprintf(text, size, "LOST after %u@%02x %u@%02x", r->line[0], r->vector[0], r->line[1], r->vector[1]);
}
static void two_lines(void) {
    static const struct run runs[8] = {
        {"I7a both to 50", 12, 12, 2, 0, MODE_PENDING_FIRST, 0},
        {"I7b both to 80", 12, 0, 4, 0, MODE_PENDING_FIRST, 0},
        {"I7c 2 to 50, 3 to 80", 12, 4, 6, 0, MODE_PENDING_FIRST | MODE_WAIT, 0},
        {"I7d 2 to 80, 3 to 50", 12, 8, 6, 0, MODE_PENDING_FIRST | MODE_WAIT, 0},
        {"I7e nested in 50", 12, 12, 2, 2, MODE_PENDING_FIRST | MODE_WAIT, 0},
        {"I7f nested in 80", 12, 0, 4, 4, MODE_PENDING_FIRST | MODE_WAIT, 0},
        {"I7g 80 during 50", 12, 4, 6, 0, MODE_WAIT, 0},
        {"I7h 50 during 80", 12, 8, 6, 0, MODE_WAIT, 0},
    };
    char text[8][40];
    unsigned intact = 0;
    for (unsigned i = 0; i < 8; ++i) {
        const struct result r = run(&runs[i]);
        order(text[i], sizeof text[i], &r);
        intact += r.registers_out && r.flags_ok && !r.escaped && r.taken == 2;
    }
    say("I7 order, line@vector (n = inside another handler, LOST = return address overwritten before it was saved): a %s; b %s; c %s; d %s", text[0], text[1], text[2], text[3]);
    say("I7 RESULT: e %s; f %s; g %s; h %s; %u of 8 came back intact", text[4], text[5], text[6], text[7], intact);
    screen_line(8, "I7 %.22s", text[0]);
    screen_line(9, "NEST %.20s", text[4]);
}

/* ------------------------------------------------------------------ I8: timer 3 at 2 kHz through vector 0x50; its count on entry is the delay */
#define NS(count) (unsigned long)((uint32_t)(count) * 1000u / 18u)
static void latency(void) {
    static const char *const phase_name[3] = {"idle loop", "USB, keys, log", "screen DMA too"};
    unsigned long worst[3] = {0, 0, 0};
    printf("I8: starting\n"); wait_ms(200);
    for (unsigned phase = 0; phase < 3; ++phase) {
        VAR(V_HOOK50) = (uint32_t)(uintptr_t)irt_fast50;
        for (unsigned i = 0; i < 16; ++i) VAR(F_HIST + 4u * i) = 0;
        VAR(F_N) = VAR(F_SUM) = VAR(F_MAX) = 0; VAR(F_MIN) = 0xffffffffu;
        apx_spr_write(0x4804, found_4804 & ~0xcu);
        apx_spr_write(0x98b4, apx_spr_read(0x98b4) | 0x20u);
        apx_spr_write(0x9830, 0x1809u); apx_spr_write(0x9838, 8999u); apx_spr_write(0x9834, 0);   /* 18 MHz / 9000 = 2 kHz, stock order */
        apx_spr_write(0x4800, 8u);
        const uint32_t start = apx_ticks();
        apx_spr_write(0x18, apx_spr_read(0x18) | 2u);
        unsigned frames = 0;
        while (apx_ticks() - start < 2u * 32768u) {
            if (!phase) { apx_watchdog_feed(); continue; }
            poll();
            if (phase == 2 && apx_display_status() == APX_DISPLAY_READY) { (void)apx_display_blit_nv21(0, 0, W, H, plane_y, plane_vu, W); ++frames; }
        }
        apx_spr_write(0x18, apx_spr_read(0x18) & ~6u);
        const uint32_t ticks = apx_ticks() - start;
        apx_spr_write(0x4800, 0); apx_spr_write(0x9830, 0);
        apx_spr_write(0x98b4, apx_spr_read(0x98b4) | 0x20u);
        display_idle();
        const uint32_t n = VAR(F_N), expected = (uint32_t)((uint64_t)ticks * 2000u / 32768u);
        worst[phase] = NS(VAR(F_MAX));
        char line[120]; unsigned length = 0;
        for (unsigned i = 0; i < 16; ++i) length += (unsigned)snprintf(line + length, sizeof line - length, " %lu", (unsigned long)VAR(F_HIST + 4u * i));
        say("I8 %s: %lu interrupts (about %lu expected), delay min %lu mean %lu max %lu ns, %u frames; per 444 ns:%s", phase_name[phase], (unsigned long)n,
            (unsigned long)expected, n ? NS(VAR(F_MIN)) : 0ul, n ? NS(VAR(F_SUM) / n) : 0ul, worst[phase], frames, line);
    }
    say("I8 RESULT: longest delay %lu ns idle, %lu ns with USB and keys, %lu ns with the screen", worst[0], worst[1], worst[2]);
    screen_line(10, "I8 MAX %lu/%lu/%lu NS", worst[0], worst[1], worst[2]);
}

/* ------------------------------------------------------------------ the reads that may stop the camera */
static const struct { uint16_t spr; const char *what; } risky[] = {
    {0x0011, "STATUS"}, {0x0002, "CPU CONFIG"}, {0x0001, "UNITS PRESENT"}, {0x0000, "VERSION"}, {0x0005, "D-CACHE CONFIG"},
    {0x0006, "I-CACHE CONFIG"}, {0x040a, "R10 SET 0"}, {0x042a, "R10 SET 1"}, {0x044a, "R10 SET 2"},
};
#define RISKY (sizeof risky / sizeof risky[0])
static unsigned selected;
static void show_choice(int reading) {
    screen_line(11, "%s %04X %s", reading ? "READING" : "NEXT", risky[selected].spr, risky[selected].what);
    screen_line(12, reading ? "FROZEN = NOT THERE" : "SHUTTER: READ (MAY FREEZE)");
    screen_line(13, "UP DOWN: CHOOSE  M: LOG");
    screen_line(14, "POWER 3S = OFF");
    screen_show();
}
static void read_risky(void) {
    /* put the handler's 0xdead.. registers into a possible second set again, just before looking for it */
    vectors_install();
    static const struct run t = {"I6 prepare", 8, 0, 4, 0, MODE_SPOIL, 0};
    (void)run(&t);
    vectors_restore();
    for (; selected < RISKY; ++selected) {
        const uint16_t spr = risky[selected].spr;
        show_choice(1);
        say("I6 reading %04x (%s): if this is the last line, the camera stopped here", spr, risky[selected].what);
        wait_ms(700);
        apx_watchdog_feed();
        const uint32_t value = irt_read(spr);
        say("I6 %04x = %08lx", spr, (unsigned long)value);
        screen_line(selected % 2 ? 7 : 6, "%04X = %08lX", spr, (unsigned long)value);
        if (spr == 0x11) {
            irt_flags((uint32_t *)scratch);
            say("I2 status register 11 = %08lx, 18 = %08lx at the same time", (unsigned long)irt_read(0x11), (unsigned long)irt_read(0x18));
        }
    }
    say("I6 RESULT: every register in the list could be read (r10 held 1010aaaa while reading; a handler's r10 was dead000a)");
    selected = 0;
}

int main(void) {
    found_4804 = apx_spr_read(0x4804); found_4800 = apx_spr_read(0x4800); found_480c = apx_spr_read(0x480c);     /* I1: before the SDK masks anything */
    const uint32_t now_18 = apx_spr_read(0x18);
    found_18 = apx_boot_context[3];
    apx_spr_write(0x18, now_18 & ~6u);                  /* both interrupt enables off (the SDK's start-up clears bit 1 only) */
    const int supply = pst_supply_high();
    if (!supply) pst_strobe_low();                      /* PA9 low before anything else is started */
    if (!apx_uart_init(115200, 6, -1)) apx_uart_console_enable(1);
    apx_usb_init();
    apx_buttons_init();
    apx_display_init();
    for (uint32_t end = apx_ticks() + 3u * 32768u; apx_display_status() != APX_DISPLAY_READY && !apx_deadline_expired(end);) {
        poll();
        if (apx_display_status() == APX_DISPLAY_ERROR) break;
    }
    apx_spr_write(0x4800, 0);
    say("irqtests build %s, strobe PA9 %s, supply PB6 %s", APX_BUILD_ID, pst_strobe_reads_high() ? "HIGH" : "low", supply ? "HIGH" : "low");
    screen_line(0, "IRQTESTS %.14s", APX_BUILD_ID);
    if (supply) {
        say("ABORT: the print head supply reads high; no test was run");
        screen_line(2, "ABORT: PB6 HIGH");
        COLOUR_BAD(); screen_show();
        for (;;) wait_ms(100);
    }
    screen_line(1, "RUNNING, ABOUT 20 S...");
    screen_show();
    wait_ms(1500);                                      /* time for the computer to find us before the first test */

    say("I1 as found: 4804 = %08lx, 4800 = %08lx, 480c = %08lx; 18 = %08lx at entry, %08lx after the SDK's start-up", (unsigned long)found_4804,
        (unsigned long)found_4800, (unsigned long)found_480c, (unsigned long)found_18, (unsigned long)now_18);
    say("I1 RESULT: at vector 50: lines %08lx, at 80: %08lx; all masked, 480c = %08lx", (unsigned long)~found_4804, (unsigned long)found_4804,
        (unsigned long)apx_spr_read(0x480c));
    screen_line(2, "I1 4804 = %08lX", (unsigned long)found_4804);
    uint32_t flags[2];
    irt_flags(flags);
    say("I2 RESULT (first half): 18 = %08lx with compare flag and carry clear, %08lx with both set: %s", (unsigned long)flags[0], (unsigned long)flags[1],
        flags[0] == flags[1] ? "it does NOT hold the flags" : "it holds flags, so it is (an alias of) the status register");
    screen_line(3, "I2 18 %s FLAGS", flags[0] == flags[1] ? "HAS NO" : "HOLDS");

    vectors_install();
    const struct verdict v50 = one_vector("I4", 1, 2);
    screen_line(4, "I4 50 %s %s %s", v50.reached ? "OK" : "NO", v50.flags ? "FLAGS" : "NOFLAGS", v50.kept ? "BANKED" : "PLAIN");
    /* I8 interrupts ordinary code thousands of times: only if I4 showed that such code is given back intact */
    if (v50.epcr && v50.flags && v50.software_enough) latency();
    else { say("I8 SKIPPED: I4 did not show that interrupted code comes back intact"); screen_line(10, "I8 SKIPPED"); }
    /* vector 0x80 after everything that needs only 0x50: less is known about it */
    const struct verdict v80 = one_vector("I5", 0, 4);
    screen_line(5, "I5 80 %s %s %s", v80.reached ? "OK" : "NO", v80.flags ? "FLAGS" : "NOFLAGS", v80.kept ? "BANKED" : "PLAIN");
    if (v50.reached || v80.reached) two_lines();
    else { say("I7 SKIPPED: no interrupt was taken"); screen_line(8, "I7 SKIPPED"); }
    vectors_restore();
    say("main part finished, vectors put back");
    screen_line(1, "FIRST PART DONE");
    show_choice(0);

    for (uint32_t last = ~0u;;) {
        wait_ms(20);
        struct apx_buttons_info keys;
        apx_buttons_get_info(&keys);
        const uint32_t pressed = keys.state & ~last;
        last = keys.state;
        if (pressed & APX_BUTTON_UP) { selected = (selected + RISKY - 1u) % RISKY; show_choice(0); }
        if (pressed & APX_BUTTON_DOWN) { selected = (selected + 1u) % RISKY; show_choice(0); }
        if (pressed & APX_BUTTON_SHUTTER) { read_risky(); show_choice(0); }
        if (pressed & APX_BUTTON_MENU) { static unsigned next; print_page(next); next = next >= page_now ? 0 : next + 1u; }
    }
}
