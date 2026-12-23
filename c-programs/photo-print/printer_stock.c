/* photo-print on the Vision Print Camera 211646: a photo through printer4's copy of the stock print path. Every register operation is copied from the stock firmware (RAM
 * addresses in re/stock-211646.dis; flash offset = RAM - 0x01ffde00; regenerate the pieces with re/printer/dis.sh START END). Nothing here comes
 * from the SDK's printer.c (the Silvergear's), which is not built.
 *
 * What this file may write, and nothing else (check_disasm.py checks the built image, check_writes.py the emulator's trace, and the
 * emulator's invented head model what reaches the head):
 *   PA9 (strobe)      bit 9 of 0x8000 SET in ONE place: strobe_pulse, after checking PB6 high and PA9 an output, for at most
 *                     PST_STROBE_UNITS_MAX delay20 units, cleared right after (stock 0x02049a00). Elsewhere bit 9 only CLEARED in 0x8000,
 *                     0x8040, 0x8080, 0x80c0, 0x8100, 0x8140, 0x81c0, 0x8200, and set in 0x8380 (pst_strobe_low, as printer1).
 *   PB6 (head supply) bit 6 of 0x8004 only: set in ONE place (pst_job), cleared on every exit path.
 *   PB5 (latch)       bit 5 of 0x8004 only: cleared then set again in head_latch (stock 0x0204adc4..0x0204adec). Its direction is written by
 *                     pst_cold_setup only; a print is refused unless PB5 is a high output, as the stock boot leaves it (0x0204aaf0..0x0204ab0c).
 *   PD13 (clock), PD15 (data)  0x800c bits 13 and 15 set/cleared in head_shift_pass only (stock 0x0204ad6c..0x0204adbc); their pin set-up
 *                     as the stock job's (0x0204af04..0x0204af48: gpio_configure(3, mask, 0, 0), gpio_write(3, mask, 0)) and back to the
 *                     entry values afterwards (head_pins_restore).
 *   0x8348 bits 0..2  the I2C pin route (stock 0x0202b664 -> 0x02027f98(18, 0) -> 0x020281b0: 0x8348 = (0x8348 & ~7) | 0), and back.
 *   0x9094 bit 7      the I2C controller off (stock 0x0202b66c..0x0202b674), and back. Only for a print, as stock (0x0204bd14).
 *   PB5, PB6, motor phases, set-up  the configuration registers of these pins, in pst_cold_setup only, and only when the stock boot has
 *                     not run (a start from the flash).
 *   Motor phases      the LEVEL bit only: PD0 = 0x800c bit 0, PE10 = 0x8010 bit 10, PA3 = 0x8000 bit 3, PE11 = 0x8010 bit 11, in
 *                     motor_half_step and motor_all_off only.
 *   PA7 (paper), PA6 (thermistor)  as printer3: set up as the stock job does, then back to their entry values; never in 0x8000.
 * Every pin write is a read-modify-write of one constant bit of one constant register (0x8348: three bits). The ADC is used through the
 * SDK's driver (adc.c) and the watchdog through the SDK's (watchdog.c).
 */
#include <string.h>
#include <appotech/soc.h>
#include <appotech/adc.h>
#include <appotech/buttons.h>
#include <appotech/watchdog.h>
#include "printer_stock.h"

const uint16_t pst_kind_base[PST_KINDS] = {0x8000, 0x8040, 0x8080, 0x80c0, 0x8100, 0x8140, 0x81c0, 0x8200, 0x8380};
const char *const pst_kind_name[PST_KINDS] = {"lvl", "dir", "pu ", "pd ", "810", "814", "fhi", "flo", "838"};
const uint8_t pst_bank_index[PST_BANKS] = {0, 1, 3, 4};
const uint16_t pst_other_regs[PST_OTHERS] = {
    0x8340, 0x8344, 0x8348,                     /* pin mux (0x8340: the UART's route to PA7, uart.c; 0x8348 bits 0..2: the I2C route) */
    0x8868,                                     /* analog/LDO control */
    0x9170, 0x9174, 0x9178,                     /* ADC control, divider, result */
    0x8840, 0x8844,                             /* clock gates (ADC = 0x8840 bit 29, 0 = on) */
    0x8848, 0x884c, 0x8850,                     /* clock routing and dividers */
    0x8858, 0x885c, 0x8860, 0x8864,             /* PLL1 control, coefficient; PLL2 */
    0x1800, 0x2000,                             /* data and instruction cache control */
    0x4800,                                     /* interrupt enables */
    0x9800,                                     /* reference timer control */
    0x9094,                                     /* I2C controller control: bit 7 = on (stock 0x0202b62c sets it, 0x0202b670 clears it) */
    0x880c,                                     /* watchdog control */
    0x908c,                                     /* UART status */
};
void pst_snapshot(struct pst_snapshot *out) {
    for (unsigned k = 0; k < PST_KINDS; ++k)
        for (unsigned b = 0; b < PST_BANKS; ++b) out->pins[k][b] = apx_spr_read(pst_kind_base[k] + 4u * pst_bank_index[b]);
    for (unsigned i = 0; i < PST_OTHERS; ++i) out->other[i] = apx_spr_read(pst_other_regs[i]);
}
uint32_t pst_other(const struct pst_snapshot *s, uint16_t reg) {
    for (unsigned i = 0; i < PST_OTHERS; ++i) if (pst_other_regs[i] == reg) return s->other[i];
    return 0xdeadbeefu;
}

const struct pst_pin pst_pins[PST_PINS] = {
    {"PB6 supply", 1, 6}, {"PA9 strobe", 0, 9}, {"PB5 latch", 1, 5}, {"PD13 clock", 2, 13}, {"PD15 data", 2, 15},
    {"PD0 motor", 2, 0}, {"PE10 motor", 3, 10}, {"PA3 motor", 0, 3}, {"PE11 motor", 3, 11}, {"PA7 paper", 0, 7}, {"PA6 therm", 0, 6},
};


/* ---- the only ways this file writes a register. Register and bit are checked when compiling; every use has a constant register, so each
 * one is a read, one constant mask and a write of a constant register in the image (check_disasm.py verifies that in the binary). */
#define PA9 0x200u
#define PA7 0x080u
#define PA6 0x040u
#define PB6 0x040u
#define PB5 0x020u
#define PD13 0x2000u
#define PD15 0x8000u
#define PD0_REG 0x800cu
#define PD0_BIT 0x0001u
#define PE10_REG 0x8010u
#define PE10_BIT 0x0400u
#define PA3_REG 0x8000u
#define PA3_BIT 0x0008u
#define PE11_REG 0x8010u
#define PE11_BIT 0x0800u
#define IS_PHASE(reg, bit) (((reg) == 0x800cu && (bit) == 0x0001u) || ((reg) == 0x8010u && (bit) == 0x0400u) || \
                            ((reg) == 0x8000u && (bit) == 0x0008u) || ((reg) == 0x8010u && (bit) == 0x0800u))
#define phase_set(reg, bit) do { _Static_assert(IS_PHASE(reg, bit), "motor phase: PD0 PE10 PA3 PE11, level register only"); \
        apx_spr_write(reg, apx_spr_read(reg) | (bit)); } while (0)
#define phase_clear(reg, bit) do { _Static_assert(IS_PHASE(reg, bit), "motor phase: PD0 PE10 PA3 PE11, level register only"); \
        apx_spr_write(reg, apx_spr_read(reg) & ~(bit)); } while (0)
#define IS_ONE_OF8(r, a, b, c, d, e, f, g, h) ((r) == (a) || (r) == (b) || (r) == (c) || (r) == (d) || (r) == (e) || (r) == (f) || (r) == (g) || (r) == (h))
#define PIN_CONFIG(r) IS_ONE_OF8(r, 0x8040u, 0x8080u, 0x80c0u, 0x8100u, 0x8140u, 0x81c0u, 0x8200u, 0x8380u)     /* never the level 0x8000 */
/* PA9: clear only, in the level, direction, pull, function and force registers of bank A */
#define pa9_clear(reg) do { _Static_assert(IS_ONE_OF8(reg, 0x8000u, 0x8040u, 0x8080u, 0x80c0u, 0x8100u, 0x8140u, 0x81c0u, 0x8200u), "PA9: bank A, clear only"); \
        apx_spr_write(reg, apx_spr_read(reg) & ~PA9); } while (0)
/* PA9: set in 0x8380 (stock 0x02033040 -> 0x020285f8(group, mask, 1)) */
#define pa9_set_8380() apx_spr_write(0x8380u, apx_spr_read(0x8380u) | PA9)
/* pa9_high() is defined just before its single use in strobe_pulse and undefined right after it. */
/* PA6 and PA7: never the level register 0x8000 */
#define pa6_set(reg) do { _Static_assert((reg) == 0x8380u || (reg) == 0x8040u || (reg) == 0x8080u, "PA6: 8380, direction, pull-up"); \
        apx_spr_write(reg, apx_spr_read(reg) | PA6); } while (0)
#define pa6_clear(reg) do { _Static_assert((reg) == 0x8100u || (reg) == 0x8140u || (reg) == 0x81c0u || (reg) == 0x8200u || (reg) == 0x80c0u, "PA6: 8100, 8140, force, pull-down"); \
        apx_spr_write(reg, apx_spr_read(reg) & ~PA6); } while (0)
#define pa6_restore(reg, entry) do { _Static_assert(PIN_CONFIG(reg), "PA6: not the level register"); \
        apx_spr_write(reg, (apx_spr_read(reg) & ~PA6) | ((entry) & PA6)); } while (0)
#define pa7_set(reg) do { _Static_assert((reg) == 0x8380u || (reg) == 0x8040u, "PA7: 8380, direction (input)"); \
        apx_spr_write(reg, apx_spr_read(reg) | PA7); } while (0)
#define pa7_clear(reg) do { _Static_assert((reg) == 0x8100u || (reg) == 0x8140u || (reg) == 0x81c0u || (reg) == 0x8200u || (reg) == 0x8080u || (reg) == 0x80c0u, \
        "PA7: 8100, 8140, force, pulls"); apx_spr_write(reg, apx_spr_read(reg) & ~PA7); } while (0)
#define pa7_restore(reg, entry) do { _Static_assert(PIN_CONFIG(reg), "PA7: not the level register"); \
        apx_spr_write(reg, (apx_spr_read(reg) & ~PA7) | ((entry) & PA7)); } while (0)
/* PB6 and PB5: the level register of bank B and nothing else */
#define pb6_low() apx_spr_write(0x8004u, apx_spr_read(0x8004u) & ~PB6)
/* pb6_high() is defined just before its single use in pst_job and undefined right after it. */
#define pb5_low() apx_spr_write(0x8004u, apx_spr_read(0x8004u) & ~PB5)
#define pb5_high() apx_spr_write(0x8004u, apx_spr_read(0x8004u) | PB5)
/* PD13 and PD15: bank D; the level bit in head_shift_pass, the configuration registers in head_pins_setup / head_pins_restore */
#define IS_HEAD_BIT(bit) ((bit) == PD13 || (bit) == PD15)
#define pd_set(reg, bit) do { _Static_assert(IS_HEAD_BIT(bit) && ((reg) == 0x800cu || (reg) == 0x838cu), "PD13/PD15: level or 838c"); \
        apx_spr_write(reg, apx_spr_read(reg) | (bit)); } while (0)
#define pd_clear(reg, bit) do { _Static_assert(IS_HEAD_BIT(bit) && ((reg) == 0x800cu || (reg) == 0x804cu || (reg) == 0x808cu || (reg) == 0x80ccu || \
        (reg) == 0x810cu || (reg) == 0x814cu || (reg) == 0x81ccu || (reg) == 0x820cu), "PD13/PD15: bank D"); \
        apx_spr_write(reg, apx_spr_read(reg) & ~(bit)); } while (0)
#define pd_restore(reg, bit, entry) do { _Static_assert(IS_HEAD_BIT(bit) && ((reg) == 0x800cu || (reg) == 0x804cu || (reg) == 0x808cu || \
        (reg) == 0x80ccu || (reg) == 0x810cu || (reg) == 0x814cu || (reg) == 0x81ccu || (reg) == 0x820cu || (reg) == 0x838cu), "PD13/PD15: bank D"); \
        apx_spr_write(reg, (apx_spr_read(reg) & ~(bit)) | ((entry) & (bit))); } while (0)

static inline uint32_t rd(uint32_t reg) { return apx_spr_read(reg); }
int pst_supply_high(void) { return (rd(0x8004) & PB6) != 0; }          /* stock gpio_read 0x020284e4: 0x8000 + 4 * group */
int pst_strobe_reads_high(void) { return (rd(0x8000) & PA9) != 0; }
unsigned pst_phases_now(void) {
    return ((rd(PD0_REG) & PD0_BIT) ? 1u : 0u) | ((rd(PE10_REG) & PE10_BIT) ? 2u : 0u) | ((rd(PA3_REG) & PA3_BIT) ? 4u : 0u) | ((rd(PE11_REG) & PE11_BIT) ? 8u : 0u);
}

/* ---- conditions for raising PB6, read only (printer3's, plus PB5) ----------------------------------------------------------------
 * The stock boot init 0x0204a9dc: PB6 output low (0x0204aa48, 0x0204aa58); phases output low (0x0204aa6c..0x0204aae8); PB5 output HIGH
 * (gpio_configure(1, 32, 0, 0) 0x0204aafc, gpio_write(1, 32, 1) 0x0204ab0c); PA9 output, low, then HIGH (0x0204ab54; here it must be low). */
static int output_level(uint32_t bank_offset, uint32_t mask, int high, int no_pullup) {
    return (high ? (rd(0x8000u + bank_offset) & mask) != 0 : !(rd(0x8000u + bank_offset) & mask)) && !(rd(0x8040u + bank_offset) & mask) &&
           !(rd(0x81c0u + bank_offset) & mask) && !(rd(0x8200u + bank_offset) & mask) && !(rd(0x8100u + bank_offset) & mask) &&
           !(rd(0x8140u + bank_offset) & mask) && (!no_pullup || !(rd(0x8080u + bank_offset) & mask));
}
unsigned pst_check(const char **why) {
    unsigned bad = 0;
    *why = "ok";
    if (!output_level(0x0c, PD0_BIT, 0, 0) || !output_level(0x10, PE10_BIT, 0, 0) || !output_level(0x00, PA3_BIT, 0, 0) || !output_level(0x10, PE11_BIT, 0, 0)) {
        bad |= PST_BAD_MOTOR; *why = "a motor phase (PD0 PE10 PA3 PE11) is not an output reading low";
    }
    if (!output_level(0x04, PB5, 1, 0)) { bad |= PST_BAD_LATCH; *why = "PB5 (latch) is not an output reading high"; }
    if (!output_level(0x00, PA9, 0, 1)) { bad |= PST_BAD_STROBE; *why = "PA9 (strobe) is not an output reading low"; }
    if (!output_level(0x04, PB6, 0, 1)) { bad |= PST_BAD_SUPPLY; *why = "PB6 (supply) is not an output reading low"; }
    return bad;
}

/* PA9 low: as printer1. Three steps, each a stock one:
 *   1. the strobe-off of the stock strobe routine, 0x02049a24..0x02049a30: 0x8000 &= ~0x200
 *   2. the pin set-up the boot init gives PA9, 0x0204ab10..0x0204ab20: gpio_configure(0, 512, 0, 0) = output, no pull
 *   3. the write that follows it, 0x0204ab24..0x0204ab30: gpio_write(0, 512, 0)
 * The stock init then writes PA9 HIGH (0x0204ab54); that is not reproduced. */
void pst_strobe_low(void) {
    pa9_clear(0x8000u);         /* 1: 0x02049a30 */
    pa9_set_8380();             /* 2: 0x02033040 -> 0x020285f8(0, 0x200, 1) */
    pa9_clear(0x8100u);         /*    0x02033050 -> 0x02028568(0, 0x200, 0) */
    pa9_clear(0x8140u);         /*    0x02033060 -> 0x0202834c(0, 0x200, 0) */
    pa9_clear(0x8040u);         /*    0x02033070 -> 0x020281dc(0, 0x200, 0): output */
    pa9_clear(0x81c0u);         /*    0x02033080 -> 0x02028718(0, 0x200, 0): force-high off (0x020287ac) */
    pa9_clear(0x8200u);         /*                                           force-low off (0x020287d0) */
    pa9_clear(0x8080u);         /*    0x02033090 -> 0x02028280(0, 0x200, 0): pull-up off (0x02028314) */
    pa9_clear(0x80c0u);         /*                                           pull-down off (0x02028338) */
    pa9_clear(0x8000u);         /* 3: 0x0204ab30 -> 0x0203324c -> 0x020283dc(0, 0x200, 0) */
}

/* A pin made an output without pulls, functions or forces: gpio_configure(group, mask, 0, 0), stock 0x0203300c, in its order, for the
 * pins the stock boot sets up and nothing else here does. */
#define SETUP_PIN(bank, bit) (((bank) == 0x04u && ((bit) == PB6 || (bit) == PB5)) || IS_PHASE(0x8000u + (bank), bit))
#define setup_output(bank, bit) do { _Static_assert(SETUP_PIN(bank, bit), "PB6 PB5 and the motor phases"); \
        apx_spr_write(0x8380u + (bank), apx_spr_read(0x8380u + (bank)) | (bit)); \
        apx_spr_write(0x8100u + (bank), apx_spr_read(0x8100u + (bank)) & ~(bit)); \
        apx_spr_write(0x8140u + (bank), apx_spr_read(0x8140u + (bank)) & ~(bit)); \
        apx_spr_write(0x8040u + (bank), apx_spr_read(0x8040u + (bank)) & ~(bit)); \
        apx_spr_write(0x81c0u + (bank), apx_spr_read(0x81c0u + (bank)) & ~(bit)); \
        apx_spr_write(0x8200u + (bank), apx_spr_read(0x8200u + (bank)) & ~(bit)); \
        apx_spr_write(0x8080u + (bank), apx_spr_read(0x8080u + (bank)) & ~(bit)); \
        apx_spr_write(0x80c0u + (bank), apx_spr_read(0x80c0u + (bank)) & ~(bit)); } while (0)
static void motor_all_off(void);
/* The printer pins as the stock boot init 0x0204a9dc leaves them, for a program started from the flash, where that init has not run: PB6
 * output low (0x0204aa48, 0x0204aa58), motor phases output low (0x0204aa6c..0x0204aae8), PB5 output high (0x0204aafc, 0x0204ab0c).
 * PB5 already a high output: the stock boot has run, and nothing is written, so that pst_check still refuses whatever else is odd.
 * PB6 reading high: nothing either. Differences from stock: the levels are written before the directions, so no pin passes through a wrong
 * level; PB6 is not raised for a moment first (0x0204aa28); PA9 is the caller's, low before this (pst_strobe_low), and stays low. */
void pst_cold_setup(void) {
    if (output_level(0x04, PB5, 1, 0) || pst_supply_high()) return;
    setup_output(0x04u, PB6);                   /* its level is low: just read */
    motor_all_off();
    setup_output(0x0cu, PD0_BIT);               /* 0x0204aa6c */
    setup_output(0x10u, PE10_BIT);              /* 0x0204aa90 */
    setup_output(0x00u, PA3_BIT);               /* 0x0204aab4 */
    setup_output(0x10u, PE11_BIT);              /* 0x0204aad8 */
    pb5_high();                                 /* 0x0204ab0c */
    setup_output(0x04u, PB5);                   /* 0x0204aafc */
}

/* ---- the strobe: the ONLY place PA9 is raised ---------------------------------------------------------------------------------------
 * Stock 0x02049a00: 0x8000 |= 0x200 (0x02049a14..0x02049a1c), delay20(count) (0x02049a20), 0x8000 &= ~0x200 (0x02049a24..0x02049a30).
 * Polarity: PA9 high = heat, inferred from the stock code (NOTES.md): this is the interval whose length the stock computes from the dot
 * count, the temperature band, the battery level and the density setting. Added here: the hard cap, and PA9 is not raised unless PB6 reads
 * high and PA9 is an output (direction bit clear) with no force bit. The SDK image runs with interrupts off (polled; startup.S clears the
 * vendor interrupt bit and no handler is installed), so nothing can stretch the pulse. Returns the units used, or 0 if PA9 was not raised. */
__attribute__((noipa)) static uint32_t strobe_pulse(uint32_t units) {    /* noipa: the compiler may not drop the cap from what callers pass */
    if (units > PST_STROBE_UNITS_MAX) units = PST_STROBE_UNITS_MAX;    /* hard cap */
    if (units == 0u) return 0u;
    if (!(rd(0x8004) & PB6) || (rd(0x8040) & PA9) || (rd(0x81c0) & PA9) || (rd(0x8100) & PA9)) return 0u;
#define pa9_high() apx_spr_write(0x8000u, apx_spr_read(0x8000u) | PA9)
    pa9_high();                                 /* 0x02049a14..0x02049a1c */
#undef pa9_high
    pst_stock_delay20(units);                   /* 0x02049a20 -> 0x020499c0: units x 20 loop passes */
    pa9_clear(0x8000u);                         /* 0x02049a24..0x02049a30 */
    return units;
}

/* ---- the head data path, stock 0x0204ad38..0x0204adec ------------------------------------------------------------------------------
 * Per bit: PD15 (0x800c bit 15) = dot on (0x0204ad78..0x0204ad84) or off (0x0204ad8c..0x0204ad9c), then PD13 high (0x0204ada0..0x0204adb0) and
 * PD13 low (0x0204adb4..0x0204adbc), no wait between. The pointer starts at the last row of the buffer (0x0204ace4: buf + line + (rows - 1)
 * * width) and steps back one row per bit (0x0204adac), so dot 383 is shifted first and dot 0 last. A bit counter r30, zeroed at the start
 * of each half-line (0x0204acf8) and incremented per bit (0x0204ad48), selects the dots: half-line 0 sends a dot only when the counter is
 * even (0x0204ad58), half-line 1 only when it is odd (0x0204ad64); 384 is even, so for bit j of any pass the counter's parity is that of
 * j + 1 = 384 - k: half-line 0 = even dots k, half-line 1 = odd dots k. A dot is on when its byte <= the pass threshold (0x0204ad6c, signed
 * compare of the unsigned byte with 8 * pass, table 0x0204abb4). Returns the number of dots sent on (stock r3, 0x0204ad7c). */
__attribute__((noipa)) static unsigned head_shift_pass(const uint8_t *buffer, unsigned width, unsigned line, unsigned threshold, unsigned half) {
    unsigned dots = 0;
    for (unsigned j = 0; j < PST_DOTS; ++j) {
        const unsigned k = PST_DOTS - 1u - j;
        if ((k & 1u) == half && buffer[k * width + line] <= threshold) { pd_set(0x800cu, PD15); ++dots; }
        else pd_clear(0x800cu, PD15);
        pd_set(0x800cu, PD13);
        pd_clear(0x800cu, PD13);
    }
    return dots;
}
/* Stock 0x0204adc4..0x0204adec: PB5 low, then high, about three instructions apart. */
__attribute__((noinline)) static void head_latch(void) {
    pb5_low();
    pb5_high();
}
/* Stock job 0x0204af04..0x0204af48, after PB6 high and delay20(50): gpio_configure(3, 0x8000, 0, 0), gpio_write(3, 0x8000, 0) (PD15), then the
 * same for 0x2000 (PD13). gpio_configure (0x0203300c): 0x8380 set, 0x8100 clear, 0x8140 clear, direction = output, force-high and
 * force-low clear (0x02028718), pull-up and pull-down clear (0x02028280). */
__attribute__((noinline)) static void head_pins_setup(void) {
    pd_set(0x838cu, PD15); pd_clear(0x810cu, PD15); pd_clear(0x814cu, PD15); pd_clear(0x804cu, PD15);
    pd_clear(0x81ccu, PD15); pd_clear(0x820cu, PD15); pd_clear(0x808cu, PD15); pd_clear(0x80ccu, PD15);
    pd_clear(0x800cu, PD15);                    /* 0x0204af24: gpio_write(3, 0x8000, 0) */
    pd_set(0x838cu, PD13); pd_clear(0x810cu, PD13); pd_clear(0x814cu, PD13); pd_clear(0x804cu, PD13);
    pd_clear(0x81ccu, PD13); pd_clear(0x820cu, PD13); pd_clear(0x808cu, PD13); pd_clear(0x80ccu, PD13);
    pd_clear(0x800cu, PD13);                    /* 0x0204af48: gpio_write(3, 0x2000, 0) */
}
/* Not a stock copy: stock gives the pins back to the I2C controller after the job with 0x020332d8 -> 0x0202b588 (route 3, 0x8380 set,
 * 0x8100 set, level high, PD13 output, PD15 input, pull-ups on, divider, 0x9094 bit 7). Here each bit goes back to the value found before
 * the job, in the same order (route, 0x8380, function, level, direction, pulls), and the controller last (i2c_restore). */
__attribute__((noinline)) static void head_pins_restore(const struct pst_snapshot *e) {
    pd_restore(0x838cu, PD13, e->pins[K_8380][2]); pd_restore(0x838cu, PD15, e->pins[K_8380][2]);
    pd_restore(0x810cu, PD13, e->pins[K_8100][2]); pd_restore(0x810cu, PD15, e->pins[K_8100][2]);
    pd_restore(0x814cu, PD13, e->pins[K_8140][2]); pd_restore(0x814cu, PD15, e->pins[K_8140][2]);
    pd_restore(0x800cu, PD13, e->pins[K_LEVEL][2]); pd_restore(0x800cu, PD15, e->pins[K_LEVEL][2]);
    pd_restore(0x804cu, PD13, e->pins[K_DIR][2]); pd_restore(0x804cu, PD15, e->pins[K_DIR][2]);
    pd_restore(0x81ccu, PD13, e->pins[K_FORCE_HIGH][2]); pd_restore(0x81ccu, PD15, e->pins[K_FORCE_HIGH][2]);
    pd_restore(0x820cu, PD13, e->pins[K_FORCE_LOW][2]); pd_restore(0x820cu, PD15, e->pins[K_FORCE_LOW][2]);
    pd_restore(0x808cu, PD13, e->pins[K_PULLUP][2]); pd_restore(0x808cu, PD15, e->pins[K_PULLUP][2]);
    pd_restore(0x80ccu, PD13, e->pins[K_PULLDOWN][2]); pd_restore(0x80ccu, PD15, e->pins[K_PULLDOWN][2]);
}
/* Stock 0x0204bd14 -> 0x02033304 -> 0x0202b648, before the job: 0x02027f98(18, 0) = 0x8348 bits 0..2 := 0 (0x020281b0..0x020281c8), then
 * 0x9094 &= ~0x80 (0x0202b66c..0x0202b674). */
__attribute__((noinline)) static void i2c_off(void) {
    apx_spr_write(0x8348u, apx_spr_read(0x8348u) & ~7u);
    apx_spr_write(0x9094u, apx_spr_read(0x9094u) & ~0x80u);
}
__attribute__((noinline)) static void i2c_route_restore(const struct pst_snapshot *e) {
    apx_spr_write(0x8348u, (apx_spr_read(0x8348u) & ~7u) | (pst_other(e, 0x8348) & 7u));
}
__attribute__((noinline)) static void i2c_controller_restore(const struct pst_snapshot *e) {
    apx_spr_write(0x9094u, (apx_spr_read(0x9094u) & ~0x80u) | (pst_other(e, 0x9094) & 0x80u));
}

/* ---- PA6 and PA7: printer3's, unchanged ----------------------------------------------------------------------------------------- */
/* Stock 0x02049a48..0x02049a64: gpio_configure(0, 64, 1, 1) = PA6 input with pull-up. */
__attribute__((noinline)) static void thermistor_pin_setup(void) {
    pa6_set(0x8380u); pa6_clear(0x8100u); pa6_clear(0x8140u); pa6_set(0x8040u);
    pa6_clear(0x81c0u); pa6_clear(0x8200u); pa6_set(0x8080u); pa6_clear(0x80c0u);
}
__attribute__((noinline)) static void thermistor_pin_restore(const struct pst_snapshot *entry) {
    pa6_restore(0x8080u, entry->pins[K_PULLUP][0]); pa6_restore(0x80c0u, entry->pins[K_PULLDOWN][0]);
    pa6_restore(0x81c0u, entry->pins[K_FORCE_HIGH][0]); pa6_restore(0x8200u, entry->pins[K_FORCE_LOW][0]);
    pa6_restore(0x8040u, entry->pins[K_DIR][0]); pa6_restore(0x8140u, entry->pins[K_8140][0]);
    pa6_restore(0x8100u, entry->pins[K_8100][0]); pa6_restore(0x8380u, entry->pins[K_8380][0]);
}
/* Stock 0x0204aee0: gpio_configure(0, 128, 1, 0) = PA7 input, no pull (the UART's output on PA7 stops here). */
__attribute__((noinline)) static void paper_pin_setup(void) {
    pa7_set(0x8380u); pa7_clear(0x8100u); pa7_clear(0x8140u); pa7_set(0x8040u);
    pa7_clear(0x81c0u); pa7_clear(0x8200u); pa7_clear(0x8080u); pa7_clear(0x80c0u);
}
__attribute__((noinline)) static void paper_pin_restore(const struct pst_snapshot *entry) {
    pa7_restore(0x8080u, entry->pins[K_PULLUP][0]); pa7_restore(0x80c0u, entry->pins[K_PULLDOWN][0]);
    pa7_restore(0x81c0u, entry->pins[K_FORCE_HIGH][0]); pa7_restore(0x8200u, entry->pins[K_FORCE_LOW][0]);
    pa7_restore(0x8040u, entry->pins[K_DIR][0]); pa7_restore(0x8140u, entry->pins[K_8140][0]);
    pa7_restore(0x8100u, entry->pins[K_8100][0]); pa7_restore(0x8380u, entry->pins[K_8380][0]);
}
/* Stock 0x02049aec: gpio_read(0, 128). 1 = no paper. */
static uint8_t paper_read(void) { return (rd(0x8000) & PA7) != 0; }

/* Stock 0x02049a68: adc_read(1). Through the SDK's ADC driver as printer1-3; every wait bounded by `deadline` and a pass count. */
#define READ_PASSES 20000u
static int thermistor_read(uint16_t *value, uint32_t deadline) {
    uint32_t end = apx_ticks() + 328u;                          /* 10 ms */
    if ((int32_t)(end - deadline) > 0) end = deadline;
    unsigned passes = 0;
    int r;
    *value = 0xffff;
    while ((r = apx_adc_begin(APX_ADC_PRINTER, 1)) == 1) {
        if (apx_deadline_expired(end) || ++passes > READ_PASSES) return -1;
        apx_buttons_poll();
    }
    if (r) return -1;
    for (;;) {
        r = apx_adc_result(APX_ADC_PRINTER, value);
        if (r == 1) return 0;
        if (r < 0) return -2;
        if (apx_deadline_expired(end) || ++passes > READ_PASSES) {
            apx_adc_release(APX_ADC_PRINTER);
            apx_adc_acquire(APX_ADC_PRINTER);
            *value = 0xffff;
            return -3;
        }
    }
}
static void thermistor_series(uint16_t *values, int8_t *errors, unsigned count) {
    for (unsigned i = 0; i < count; ++i) errors[i] = (int8_t)thermistor_read(&values[i], apx_ticks() + 328u);
}
static int therm_plausible(int err, unsigned v) { return !err && v > PST_THERM_SHORT && v < PST_THERM_OPEN; }

/* Stock 0x02049a74..0x02049ad8: l.sflesi r4,404 -> 8; 449 -> 7; 499 -> 6; 549 -> 5; 599 -> 4; 649 -> 3; 699 -> 2; 749 -> 1; else 0. */
const uint16_t pst_band_limit[8] = {404, 449, 499, 549, 599, 649, 699, 749};
unsigned pst_temperature_band(unsigned adc) {
    for (unsigned i = 0; i < 8; ++i) if (adc <= pst_band_limit[i]) return 8u - i;
    return 0;
}
/* Stock 0x0204abe8..0x0204ac38 (t by band) and 0x0204ac94..0x0204acc4: 3 * (t + b + 8 + 9 * density). */
unsigned pst_base_count(unsigned band) {
    static const int8_t t[8] = {24, 20, 20, 16, 8, 4, -8, -8};
    if (band > 7u) return 0;
    const int v = 3 * (t[band] + (int)PST_BATTERY_TERM + 8 + 9 * (int)PST_DENSITY);
    return v > 0 ? (unsigned)v : 0u;
}

/* Passes that heat a byte v (stock rule: pass p heats when v <= 8 p): 32 - ceil(v / 8), 0 from v = 249 on. */
static unsigned passes_of(unsigned v) { return v > 248u ? 0u : 32u - (v + 7u) / 8u; }
void pst_buffer_figures(const uint8_t *buffer, unsigned lines, struct pst_buffer_info *out) {
    unsigned dark = 0, heated = 0;
    if (lines > PST_PRINT_LINES_MAX) lines = PST_PRINT_LINES_MAX;
    for (unsigned i = 0; i < PST_DOTS * lines; ++i) {
        const unsigned v = buffer[i];
        if (v <= 128u) ++dark;
        heated += passes_of(v);
    }
    out->lines = lines; out->dark = dark; out->heated = heated;
    out->heated_percent = lines ? (unsigned)((uint64_t)heated * 100u / (PST_DOTS * lines * PST_PASSES)) : 0u;
    out->ok = lines > 0u && (uint64_t)heated * 100u <= (uint64_t)PST_HEAT_PERCENT_MAX * PST_DOTS * lines * PST_PASSES;
}

/* ---- the motor (printer3's, plus the print loop's routine) ------------------------------------------------------------------------- */
const uint8_t pst_half_step_table[8] = {0x5, 0x4, 0x6, 0x2, 0xa, 0x8, 0x9, 0x1};
/* Two cycle positions, as stock keeps two bytes: the feed routine's 0x02082e81 (0 or 4) and the print routine's 0x02082e82 (0 or 1). Both are
 * in zeroed memory after the stock boot (inference) and kept across presses. */
static uint8_t feed_next_index, print_flag;

/* One half-step: the four writes in stock order PD0, PE10, PA3, PE11 (0x0204a794..0x0204a7cc; 0x0204a524..0x0204a588 in the print routine) */
__attribute__((noinline)) static void motor_half_step(unsigned pattern) {
    if (pattern & 1u) phase_set(PD0_REG, PD0_BIT); else phase_clear(PD0_REG, PD0_BIT);
    if (pattern & 2u) phase_set(PE10_REG, PE10_BIT); else phase_clear(PE10_REG, PE10_BIT);
    if (pattern & 4u) phase_set(PA3_REG, PA3_BIT); else phase_clear(PA3_REG, PA3_BIT);
    if (pattern & 8u) phase_set(PE11_REG, PE11_BIT); else phase_clear(PE11_REG, PE11_BIT);
}
/* Stock 0x0204a454, first part (0x0204a468..0x0204a4a4): all four phases low, in that order. */
__attribute__((noinline)) static void motor_all_off(void) {
    phase_clear(PD0_REG, PD0_BIT);
    phase_clear(PE10_REG, PE10_BIT);
    phase_clear(PA3_REG, PA3_BIT);
    phase_clear(PE11_REG, PE11_BIT);
}
/* Stock 0x0204a75c: four half-steps of one half of the cycle, delay500(50) after each. */
__attribute__((noinline)) static unsigned motor_four_half_steps(void) {
    const unsigned first = feed_next_index & 4u;
    for (unsigned i = 0; i < 4u; ++i) {
        motor_half_step(pst_half_step_table[first + i]);
        pst_stock_delay500(PST_HALF_STEP_UNITS);
    }
    feed_next_index = (uint8_t)(first ^ 4u);
    return 4u;
}
/* Stock 0x0204a4e8(arg = pass + 32 * half-line): one half-step only at arg 0, 16, 32, 48, table entry 4 * flag + arg / 16 (flag = byte
 * 0x02082e82: 0 -> entries 0..3, 1 -> entries 4..7; set to 1 at arg 48 with flag 0 (0x0204a594 -> 0x0204a744), to 0 at arg 48 with flag 1
 * (0x0204a6e4)), then delay500(20). Returns 1 if a half-step was made. */
__attribute__((noinline)) static unsigned motor_print_step(unsigned arg) {
    if (arg & 15u || arg > 48u) return 0;
    motor_half_step(pst_half_step_table[4u * print_flag + arg / 16u]);
    pst_stock_delay500(PST_PRINT_STEP_UNITS);
    if (arg == 48u) print_flag ^= 1u;
    return 1;
}

const char *const pst_outcome_name[] = {"not run", "refused (pins)", "refused: picture too dark (heat limit) or empty", "refused: no paper", "refused: too hot (band 8)",
                                        "refused: thermistor reading implausible", "done", "stopped: paper ran out", "stopped: time cap reached",
                                        "stopped: head got hot", "stopped: thermistor reading implausible", "stopped: strobe budget",
                                        "stopped: strobe not raised (PB6 or PA9 wrong)"};

/* ---- the print: stock 0x0204ab68 with the stock job's arguments (buffer, mode 0 = gray, density, width = lines, height = 384, battery).
 * Returns PST_DONE or the reason it stopped. Called with PB6 high, the phases low, the head pins set up. */
static enum pst_outcome print_lines(struct pst_job *j, const uint8_t *buffer, unsigned width, uint32_t print_deadline, uint32_t supply_deadline) {
    /* 0x0204abd0: the band, read once at the start of the print, sets the count for every pass of every line */
    j->therm_print_err = (int8_t)thermistor_read(&j->therm_print, supply_deadline);
    if (!therm_plausible(j->therm_print_err, j->therm_print)) return PST_REFUSED_THERM;     /* our addition */
    j->band_print = pst_temperature_band(j->therm_print);
    if (j->band_print == 8u) return PST_REFUSED_HOT;                                         /* 0x0204abe4: return 255 */
    j->base_count = pst_base_count(j->band_print);
    j->therm_line_min = j->therm_line_max = j->therm_line_last = j->therm_print;
    j->print_flag_first = print_flag;
    j->t_print_start = apx_ticks();
    j->therm_trace[0] = j->therm_print;
    for (unsigned line = 0; line < width; ++line) {                            /* 0x0204accc: column r2 = 0 .. width - 1 */
        uint32_t line_units = 0;
        for (unsigned half = 0; half < 2u; ++half) {                           /* 0x0204ace0 r20 = 0, 0x0204ae30 r20 = 1 */
            if (apx_deadline_expired(print_deadline) || apx_deadline_expired(supply_deadline)) return PST_CAPPED;     /* our addition */
            for (unsigned pass = 0; pass < PST_PASSES; ++pass) {               /* 0x0204acf0 r18 = 0 .. 31 */
                j->half_steps_print += motor_print_step(pass + 32u * half);    /* 0x0204ad2c */
                const unsigned dots = head_shift_pass(buffer, width, line, 8u * pass, half);  /* 0x0204ad18 threshold, 0x0204ad38..0x0204adc0 */
                head_latch();                                                  /* 0x0204adc4..0x0204adec */
                uint32_t count = (dots >> 3) + j->base_count;                  /* 0x0204adf0..0x0204adf8 */
                if (count > PST_COUNT_LIMIT) count = PST_COUNT_LIMIT;          /* 0x0204adfc..0x0204ae04 */
                if (count > PST_STROBE_UNITS_MAX) count = PST_STROBE_UNITS_MAX; /* our cap (strobe_pulse applies it again) */
                if (line_units + count > PST_LINE_UNITS_MAX) return PST_STOPPED_BUDGET;      /* our addition: cannot happen with the cap */
                const uint32_t used = strobe_pulse(count);                     /* 0x0204ae0c -> 0x02049a00 */
                if (used != count) { ++j->strobes_refused; return PST_STOPPED_STROBE; }       /* our addition */
                ++j->strobes; j->strobe_units += used; line_units += used; j->dot_strobes += dots;
                if (used > j->strobe_units_max) j->strobe_units_max = used;
            }
            apx_watchdog_feed(); ++j->watchdog_feeds;                          /* 0x0204ae18 -> 0x02027f48 */
            ++j->paper_halflines_checked;
            if (paper_read()) return PST_PAPER_OUT;                            /* 0x0204ae1c..0x0204ae24: return 8 */
        }
        if (line_units > j->line_units_max) j->line_units_max = line_units;
        j->lines_printed = line + 1u;
        /* our addition: the thermistor after every line (stock reads it once per print) */
        uint16_t v; const int err = thermistor_read(&v, supply_deadline);
        ++j->therm_line_reads;
        if (!therm_plausible(err, v)) { j->therm_line_last = err ? 0xffffu : v; return PST_STOPPED_THERM; }
        j->therm_line_last = v;
        if ((line + 1u) % 32u == 0u || line + 1u == width) j->therm_trace[(line + 32u) / 32u < PST_THERM_TRACE ? (line + 32u) / 32u : PST_THERM_TRACE - 1u] = v;
        if (v < j->therm_line_min) j->therm_line_min = v;
        if (v > j->therm_line_max) j->therm_line_max = v;
        if (pst_temperature_band(v) == 8u) return PST_STOPPED_HOT;   /* the stock refusal band, checked after every line (stock: only at the start) */
    }
    return PST_DONE;
}

/* ---- one press. The stock print job 0x0204ae8c, called from 0x0204bd60 after the I2C controller is switched off (0x0204bd14) and 13
 * interrupt sources are masked (0x0204bd34 -> 0x02049fe0(0); this SDK image has none enabled):
 *   0x0204aee0  gpio_configure(0, 128, 1, 0)       PA7 input, no pull                           -> paper_pin_setup
 *   0x0204aef4  gpio_write(1, 64, 1)               PB6 HIGH                                     -> pb6_high
 *   0x0204af00  delay20(50)
 *   0x0204af04..0x0204af48  PD15, PD13: outputs, low                                            -> head_pins_setup (print only)
 *   0x0204af50  delay20(500)
 *   0x0204af54  paper = gpio_read(0, 128)          1 -> return 8                                -> refuse
 *   0x0204af68  thermistor 0x02049a48              band 8 -> return 9                           -> refuse (also a failed or implausible read)
 *   0x0204af78  battery level byte == 1 -> return 11                                            -> not reproduced (no battery reading here)
 *   0x0204af8c  0x0204a454(1): phases low, PB6 high (again), delay500(20)                       -> motor_all_off, delay500(20)
 *   0x0204afa8  print 0x0204ab68; 8 (no paper) -> exit without the feed (0x0204afac..0x0204afb4)    -> print_lines (print only)
 *   0x0204afb8  feed 40 x {0x0204a75c, delay500(120), 0x0204a75c, delay500(120)} = 80 lines     -> feed loop, paper read per line (ours)
 *   0x0204afe4  every exit: 0x0204a454(0) = phases low, PB6 low (0x0204a4d0); PB6 low again (0x0204b008)
 * and after the job 0x0204bd68 -> 0x020332d8: the I2C pins and controller back on              -> head_pins_restore, i2c restores */
void pst_job(struct pst_job *j, const uint8_t *buffer, unsigned lines, unsigned feed_lines) {
    const unsigned print = buffer != 0;
    memset(j, 0, sizeof *j);
    if (feed_lines > PST_LINES_MAX) feed_lines = PST_LINES_MAX;
    if (lines > PST_PRINT_LINES_MAX) lines = PST_PRINT_LINES_MAX;
    j->print = print;
    j->lines_asked = print ? lines : 0u;
    j->asked_feed = feed_lines;
    j->outcome = PST_NOT_RUN;
    pst_snapshot(&j->before);
    j->refused = pst_check(&j->why);
    if (j->refused) { j->outcome = PST_REFUSED_PINS; pst_snapshot(&j->after); return; }     /* nothing written */
    if (print) {
        pst_buffer_figures(buffer, lines, &j->buffer_info);
        if (!j->buffer_info.ok) { j->outcome = PST_REFUSED_BUFFER; j->why = "picture heats more than the allowed share of dot-passes, or has no line"; pst_snapshot(&j->after); return; }
    }

    apx_adc_acquire(APX_ADC_PRINTER);
    j->pins_set_up = 1;
    thermistor_pin_setup();
    thermistor_series(j->therm_before, j->therm_before_err, PST_READS_OFF);
    paper_pin_setup();                                          /* 0x0204aee0 */
    j->paper_off = paper_read();

    j->refused = pst_check(&j->why);                            /* once more, immediately before */
    if (j->refused) j->outcome = PST_REFUSED_PINS;
    else {
        if (print) { i2c_off(); j->head_pins_set_up = 1; }       /* 0x0204bd14, before the job */
        apx_watchdog_start(PST_WINDOW_WATCHDOG, APX_WATCHDOG_MANUAL);
        j->watchdog_feeds = 1;
        const uint32_t start = apx_ticks(), supply_deadline = start + PST_MS_TICKS(PST_SUPPLY_CAP_MS);
#define pb6_high() apx_spr_write(0x8004u, apx_spr_read(0x8004u) | PB6)
        pb6_high();                                             /* 0x0204aef4: gpio_write(1, 64, 1) */
#undef pb6_high
        j->supply_raised = 1;
        j->t_on = start;
        pst_stock_delay20(50);                                  /* 0x0204af00 */
        if (print) head_pins_setup();                           /* 0x0204af04..0x0204af48 */
        pst_stock_delay20(500);                                 /* 0x0204af50 */
        j->paper_on = paper_read();                             /* 0x0204af54 */
        j->therm_on = 0xffff; j->therm_on_err = -9;
        if (j->paper_on) j->outcome = PST_REFUSED_NO_PAPER;     /* 0x0204af60: return 8 */
        else {
            j->therm_on_err = (int8_t)thermistor_read(&j->therm_on, supply_deadline);  /* 0x0204af68 -> 0x02049a48 */
            if (!therm_plausible(j->therm_on_err, j->therm_on)) j->outcome = PST_REFUSED_THERM;
            else if ((j->band_on = pst_temperature_band(j->therm_on)) == 8u) j->outcome = PST_REFUSED_HOT;   /* 0x0204af70: return 9 */
        }
        if (j->outcome == PST_NOT_RUN) {
            motor_all_off();                                    /* 0x0204af8c -> 0x0204a454(1): phases low ... */
            pst_stock_delay500(PST_SUPPLY_SETTLE_UNITS);        /* ... PB6 high (already), delay500(20) (0x0204a4c4) */
            j->outcome = PST_DONE;
            if (print) {
                j->outcome = print_lines(j, buffer, lines, apx_ticks() + PST_MS_TICKS(PST_PRINT_CAP_MS), supply_deadline);   /* 0x0204afa8 */
                j->t_print_end = apx_ticks();
                pa9_clear(0x8000u);                             /* PA9 is already low here (strobe_pulse); belt and braces */
            }
            if (j->outcome == PST_DONE) {                       /* 0x0204afb8: the feed, only after a print that finished */
                const uint32_t motion_deadline = apx_ticks() + PST_MS_TICKS(PST_MOTION_CAP_MS);
                j->feed_index_first = feed_next_index;
                j->t_feed_start = apx_ticks();
                for (unsigned line = 0; line < feed_lines && line < PST_LINES_MAX; ++line) {
                    if (apx_deadline_expired(motion_deadline) || apx_deadline_expired(supply_deadline)) { j->outcome = PST_CAPPED; break; }
                    j->half_steps_feed += motor_four_half_steps();          /* 0x0204afbc / 0x0204afcc -> 0x0204a75c */
                    pst_stock_delay500(PST_LINE_PAUSE_UNITS);               /* 0x0204afc8 / 0x0204afd8 */
                    j->lines_fed = line + 1u;
                    apx_watchdog_feed(); ++j->watchdog_feeds;
                    const uint8_t paper = paper_read();                     /* not stock in the feed */
                    if (line < PST_LINE_LOG) j->paper_line[line] = paper;
                    if (paper) { j->outcome = PST_PAPER_OUT; break; }
                }
                j->t_feed_end = apx_ticks();
                j->feed_index_next = feed_next_index;
            }
        }
        j->paper_end = paper_read();
        pst_snapshot(&j->during);                               /* the last phase still held (or all low if nothing moved) */
        pa9_clear(0x8000u);                                     /* every exit: PA9 low (it is; belt and braces) */
        motor_all_off();                                        /* 0x0204afe8 -> 0x0204a454(0) */
        j->phases_after_off = pst_phases_now();
        pb6_low();                                              /* 0x0204a4d0 */
        pb6_low();                                              /* 0x0204b008 */
        j->t_off = apx_ticks();
        j->pb6_after_off = rd(0x8004) & PB6;
        apx_watchdog_start(5, APX_WATCHDOG_AUTOMATIC);          /* back to the SDK runtime's own setting */
        j->paper_after = paper_read();
        if (j->head_pins_set_up) {                              /* 0x0204bd68 -> 0x020332d8, done our way */
            i2c_route_restore(&j->before);
            head_pins_restore(&j->before);
            i2c_controller_restore(&j->before);
        }
    }
    paper_pin_restore(&j->before);
    thermistor_series(j->therm_after, j->therm_after_err, PST_READS_OFF);
    thermistor_pin_restore(&j->before);
    apx_adc_release(APX_ADC_PRINTER);
    j->pa9_after = pst_strobe_reads_high();
    pst_snapshot(&j->after);
}
