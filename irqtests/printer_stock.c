/* First, unpowered printer experiment on the Vision Print Camera 211646: the register operations, each one copied from the stock
 * firmware (RAM addresses in re/stock-211646.dis; flash offset = RAM - 0x01ffde00). The quoted stock instructions are in NOTES.md and
 * stock-listing.txt. Nothing here comes from the SDK's printer.c (the Silvergear's), which is not built.
 *
 * What this file may write, and nothing else (check_disasm.py checks the built image, check_writes.py the emulator's trace):
 *   PA9 (strobe)      bit 9 CLEARED in 0x8000 level, 0x8040 direction, 0x8080 pull-up, 0x80c0 pull-down, 0x8100, 0x8140, 0x81c0 force-high,
 *                     0x8200 force-low; bit 9 SET in 0x8380 only (the stock gpio_configure sets it for every pin it configures).
 *                     No macro below can set bit 9 of the level, pull-up or force-high register: PA9 cannot be driven or pulled high.
 *   PA6 (thermistor)  bit 6 as the stock thermistor read sets it up (input, pull-up), then back to its entry value. Never 0x8000.
 *   timer 3           0x9830, 0x9834, 0x9838 (a counter; no pin).
 * Every bank A write is a read-modify-write of one constant bit, so PA7 (UART TX), PA3 (motor phase) and the rest keep what they had.
 * Banks B, D and E are only read. The ADC is used through the SDK's driver (adc.c), as the key ladder does.
 */
#include <appotech/soc.h>
#include <appotech/adc.h>
#include <appotech/buttons.h>
#include "printer_stock.h"

const uint16_t pst_kind_base[PST_KINDS] = {0x8000, 0x8040, 0x8080, 0x80c0, 0x8100, 0x8140, 0x81c0, 0x8200, 0x8380};
const char *const pst_kind_name[PST_KINDS] = {"lvl", "dir", "pu ", "pd ", "810", "814", "fhi", "flo", "838"};
const uint8_t pst_bank_index[PST_BANKS] = {0, 1, 3, 4};
const uint16_t pst_other_regs[PST_OTHERS] = {
    0x8340, 0x8344, 0x8348,                     /* pin mux */
    0x8868,                                     /* analog/LDO control */
    0x9170, 0x9174, 0x9178,                     /* ADC control, divider, result */
    0x8840, 0x8844,                             /* clock gates (ADC = 0x8840 bit 29, 0 = on) */
    0x8848, 0x884c, 0x8850,                     /* clock routing and dividers (bootstrap 0x166c: 0x884c low byte = 1) */
    0x8858, 0x885c, 0x8860, 0x8864,             /* PLL1 control, coefficient; PLL2 */
    0x1800, 0x2000,                             /* data and instruction cache control */
    0x4800,                                     /* interrupt enables */
    0x9800,                                     /* reference timer control */
    0x9830, 0x9834, 0x9838,                     /* timer 3 control, count, reload */
};
void pst_snapshot(struct pst_snapshot *out) {
    for (unsigned k = 0; k < PST_KINDS; ++k)
        for (unsigned b = 0; b < PST_BANKS; ++b) out->pins[k][b] = apx_spr_read(pst_kind_base[k] + 4u * pst_bank_index[b]);
    for (unsigned i = 0; i < PST_OTHERS; ++i) out->other[i] = apx_spr_read(pst_other_regs[i]);
}

const struct pst_pin pst_pins[PST_PINS] = {
    {"PB6 supply", 1, 6}, {"PA9 strobe", 0, 9}, {"PB5 latch", 1, 5}, {"PD13 clock", 2, 13}, {"PD15 data", 2, 15},
    {"PD0 motor", 2, 0}, {"PE10 motor", 3, 10}, {"PA3 motor", 0, 3}, {"PE11 motor", 3, 11}, {"PA7 paper", 0, 7}, {"PA6 therm", 0, 6},
};

/* ---- the only ways this file writes a pin register. Register and bit are checked when compiling; every use has a constant register, so
 * each one is a read, one constant mask and a write of a constant register in the image (check_disasm.py verifies that in the binary). */
#define PA9 0x200u
#define PA6 0x040u
#define IS_ONE_OF8(r, a, b, c, d, e, f, g, h) ((r) == (a) || (r) == (b) || (r) == (c) || (r) == (d) || (r) == (e) || (r) == (f) || (r) == (g) || (r) == (h))
/* PA9: clear only, in the level, direction, pull, function and force registers of bank A */
#define pa9_clear(reg) do { _Static_assert(IS_ONE_OF8(reg, 0x8000u, 0x8040u, 0x8080u, 0x80c0u, 0x8100u, 0x8140u, 0x81c0u, 0x8200u), "PA9: bank A, clear only"); \
        apx_spr_write(reg, apx_spr_read(reg) & ~PA9); } while (0)
/* PA9: the one bit that is set, in 0x8380 (stock 0x02033040 -> 0x020285f8(group, mask, 1)) */
#define pa9_set_8380() apx_spr_write(0x8380u, apx_spr_read(0x8380u) | PA9)
/* PA6: never the level register 0x8000 */
#define pa6_set(reg) do { _Static_assert((reg) == 0x8380u || (reg) == 0x8040u || (reg) == 0x8080u, "PA6: 8380, direction, pull-up"); \
        apx_spr_write(reg, apx_spr_read(reg) | PA6); } while (0)
#define pa6_clear(reg) do { _Static_assert((reg) == 0x8100u || (reg) == 0x8140u || (reg) == 0x81c0u || (reg) == 0x8200u || (reg) == 0x80c0u, "PA6: 8100, 8140, force, pull-down"); \
        apx_spr_write(reg, apx_spr_read(reg) & ~PA6); } while (0)
#define pa6_restore(reg, entry) do { _Static_assert(IS_ONE_OF8(reg, 0x8380u, 0x8040u, 0x8080u, 0x80c0u, 0x8100u, 0x8140u, 0x81c0u, 0x8200u), "PA6: not the level register"); \
        apx_spr_write(reg, (apx_spr_read(reg) & ~PA6) | ((entry) & PA6)); } while (0)

int pst_supply_high(void) { return (apx_spr_read(0x8004) & 0x40u) != 0; }      /* PB6; stock gpio_read 0x020284e4: 0x8000 + 4*1 */
int pst_strobe_reads_high(void) { return (apx_spr_read(0x8000) & PA9) != 0; }

/* PA9 low. Three steps, each a stock one:
 *   1. the strobe-off of the stock strobe routine, 0x02049a24..0x02049a30: 0x8000 &= ~0x200 (l.addi r4,r0,-513; l.and; l.mtspr r2,r3,0x0)
 *   2. the pin set-up the boot init gives PA9, 0x0204ab10..0x0204ab20: gpio_configure(0, 512, 0, 0) = output, no pull
 *   3. the write that follows it, 0x0204ab24..0x0204ab30: gpio_write(0, 512, 0)
 * The stock init does 2, 3 and then writes PA9 HIGH (0x0204ab54); that last write is not reproduced. Step 1 comes first here (the stock
 * init has no such step) so that the level bit is already 0 if step 2 is what turns the pin into an output. */
void pst_strobe_low(void) {
    pa9_clear(0x8000u);         /* 1: 0x02049a30 */
    pa9_set_8380();             /* 2: 0x02033040 -> 0x020285f8(0, 0x200, 1): 0x8380 |= mask */
    pa9_clear(0x8100u);         /*    0x02033050 -> 0x02028568(0, 0x200, 0): 0x8100 &= ~mask */
    pa9_clear(0x8140u);         /*    0x02033060 -> 0x0202834c(0, 0x200, 0): 0x8140 &= ~mask */
    pa9_clear(0x8040u);         /*    0x02033070 -> 0x020281dc(0, 0x200, 0): 0x8040 &= ~mask, output */
    pa9_clear(0x81c0u);         /*    0x02033080 -> 0x02028718(0, 0x200, 0): force-high off */
    pa9_clear(0x8200u);         /*                                           force-low off */
    pa9_clear(0x8080u);         /*    0x02033090 -> 0x02028280(0, 0x200, 0): pull-up off */
    pa9_clear(0x80c0u);         /*                                           pull-down off */
    pa9_clear(0x8000u);         /* 3: 0x0204ab30 -> 0x0203324c -> 0x020283dc(0, 0x200, 0): 0x8000 &= ~mask */
}

/* Stock 0x02049a48..0x02049a64: gpio_configure(0, 64, 1, 1) = PA6 input with pull-up (r3 = 0, r4 = 64, r5 = 1, r6 = r5). */
void pst_thermistor_pin_setup(void) {
    pa6_set(0x8380u);           /* 0x02033040 -> 0x020285f8(0, 0x40, 1) */
    pa6_clear(0x8100u);         /* 0x02033050 -> 0x02028568(0, 0x40, 0) */
    pa6_clear(0x8140u);         /* 0x02033060 -> 0x0202834c(0, 0x40, 0) */
    pa6_set(0x8040u);           /* 0x02033070 -> 0x020281dc(0, 0x40, 1): input */
    pa6_clear(0x81c0u);         /* 0x02033080 -> 0x02028718(0, 0x40, 0) */
    pa6_clear(0x8200u);
    pa6_set(0x8080u);           /* 0x02033090 -> 0x02028280(0, 0x40, 1): bit 0 of the pull argument = pull-up on */
    pa6_clear(0x80c0u);         /*                                       bit 1 clear = pull-down off */
}
/* Not stock (the stock firmware leaves PA6 as the read set it): put PA6's bit back, pulls and force first, direction after. */
void pst_thermistor_pin_restore(const struct pst_snapshot *entry) {
    pa6_restore(0x8080u, entry->pins[2][0]);
    pa6_restore(0x80c0u, entry->pins[3][0]);
    pa6_restore(0x81c0u, entry->pins[6][0]);
    pa6_restore(0x8200u, entry->pins[7][0]);
    pa6_restore(0x8040u, entry->pins[1][0]);
    pa6_restore(0x8140u, entry->pins[5][0]);
    pa6_restore(0x8100u, entry->pins[4][0]);
    pa6_restore(0x8380u, entry->pins[8][0]);
}
/* Stock 0x02049a68..0x02049a6c: adc_read(1) = 0x02032c74: clock gate on (0x8840 bit 29 cleared, 0x02027730(29, 1)), 0x9170 = 0x10 | channel
 * (0x0202c150..6c), 0x9174 = 144000000 / (2 * 1000000) - 1 = 71 (0x0202c184), 0x9170 |= 0x80 (0x0202c1b4), wait while 0x9170 bit 6
 * (0x0202c1f0, at most 0x8ffff passes), result 0x9178 & 0x3ff (0x0202c218..24). One conversion, no settling delay.
 * Here the same registers are written by the SDK's driver (appotech-sdk/src/adc.c: gate, 0x9174 = 71 = APX_BUTTON_ADC_DIVIDER,
 * 0x9170 = 0x10 | channel, |= 0x80, bit 6, 0x9178 & 1023), because the key ladder polls the same converter. That driver starts the
 * conversion at least one reference tick (30 us) after selecting the channel and reads the result at least one tick after starting:
 * longer than the stock code, never shorter. Both waits here are bounded by the reference counter (10 ms). */
int pst_thermistor_read(uint16_t *value) {
    int r;
    uint32_t end = apx_ticks() + 328u;
    while ((r = apx_adc_begin(APX_ADC_PRINTER, 1)) == 1) {      /* 1: the key ladder's conversion is in flight; let it collect its result */
        if (apx_deadline_expired(end)) return -1;
        apx_buttons_poll();
    }
    if (r) return -1;
    end = apx_ticks() + 328u;
    for (;;) {
        r = apx_adc_result(APX_ADC_PRINTER, value);
        if (r == 1) return 0;
        if (r < 0) return -2;                                  /* the driver's own 5 ms limit */
        if (apx_deadline_expired(end)) return -3;
    }
}
/* Stock 0x02049a74..0x02049ad8: l.sflesi r4,404 -> 8; 449 -> 7; 499 -> 6; 549 -> 5; 599 -> 4; 649 -> 3; 699 -> 2; 749 -> 1; else 0. */
const uint16_t pst_band_limit[8] = {404, 449, 499, 549, 599, 649, 699, 749};
unsigned pst_temperature_band(unsigned adc) {
    for (unsigned i = 0; i < 8; ++i) if (adc <= pst_band_limit[i]) return 8u - i;
    return 0;
}

/* ---- timer 3 ----------------------------------------------------------------------------------------------------------------------
 * The stock timer set-up 0x020290b0 writes, for timer 3 (0x02029158..0x02029164): 0x9830 = prescaler << 11 | 9, 0x9838 = reload,
 * 0x9834 = 0, with prescaler 3 or 7 and reload = (144000000 / hz >> prescaler) - 1 (0x020290c4..0x020290f0). Prescaler 7 and reload 0xffff
 * make it a free-running 16-bit counter at 144 MHz / 128 = 1.125 MHz by that formula; the rate is measured here against the 32768 Hz
 * reference counter before it is used. (0x3809/0xffff is also what the SDK's Silvergear printer driver uses.) */
void pst_timer3_start(uint32_t saved[3]) {
    saved[0] = apx_spr_read(0x9830); saved[1] = apx_spr_read(0x9838); saved[2] = apx_spr_read(0x9834);
    apx_spr_write(0x9830, 0x3809u);         /* 0x02029158 */
    apx_spr_write(0x9838, 0xffffu);         /* 0x02029160 */
    apx_spr_write(0x9834, 0);               /* 0x02029164 */
}
void pst_timer3_restore(const uint32_t saved[3]) {
    apx_spr_write(0x9830, 0);
    apx_spr_write(0x9838, saved[1]); apx_spr_write(0x9834, saved[2]); apx_spr_write(0x9830, saved[0]);
}
static inline uint32_t reference(void) { return apx_spr_read(0x9804) & 0x3fffu; }
uint32_t pst_timer3_counts_per_1024_ticks(void) {
    uint32_t first = reference(), start;
    do start = reference(); while (start == first);                    /* a tick edge */
    apx_spr_write(0x9834, 0);
    while (((reference() - start) & 0x3fffu) < 1024u) {}
    return apx_spr_read(0x9834) & 0xffffu;
}
__attribute__((noinline)) uint32_t pst_time_counts(void (*function)(uint32_t), uint32_t argument) {
    apx_spr_write(0x9834, 0);
    function(argument);
    return apx_spr_read(0x9834) & 0xffffu;
}
__attribute__((noinline)) uint32_t pst_time_ticks(void (*function)(uint32_t), uint32_t argument) {
    uint32_t first = reference(), start;
    do start = reference(); while (start == first);
    function(argument);
    return (reference() - start) & 0x3fffu;
}
