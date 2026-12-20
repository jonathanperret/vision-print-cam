/* Printer step 2 on the Vision Print Camera 211646: the register operations, each one copied from the stock firmware (RAM addresses in
 * re/mine.dis; flash offset = RAM - 0x01ffde00; regenerate the pieces with re/printer/dis.sh). Nothing here comes from the SDK's
 * printer.c (the Silvergear's), which is not built.
 *
 * What this file may write, and nothing else (check_disasm.py checks the built image, check_writes.py the emulator's trace):
 *   PB6 (head supply) bit 6 of 0x8004 (bank B level) only: set in ONE place (pst_window, after pst_check), cleared. No other bank B
 *                     register, no other bit. Its direction is not written: the window refuses to run unless PB6 is already an output.
 *   PA9 (strobe)      bit 9 CLEARED in 0x8000 level, 0x8040 direction, 0x8080 pull-up, 0x80c0 pull-down, 0x8100, 0x8140, 0x81c0 force-high,
 *                     0x8200 force-low; bit 9 SET in 0x8380 only. No macro below can set bit 9 of the level, pull-up or force-high register.
 *   PA7 (paper)       bit 7 as stock gpio_configure(0, 128, 1, 0) sets it (input, no pull), then back to its entry value. Never 0x8000.
 *   PA6 (thermistor)  bit 6 as stock gpio_configure(0, 64, 1, 1) sets it (input, pull-up), then back to its entry value. Never 0x8000.
 * Every pin write is a read-modify-write of one constant bit of one constant register. Banks D and E are only read: the motor phases
 * (PD0 PE10 PA3 PE11), the latch PB5, the head clock PD13 and data PD15 are never written. The ADC is used through the SDK's driver
 * (adc.c) and the watchdog through the SDK's (watchdog.c).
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
    0x8340, 0x8344, 0x8348,                     /* pin mux (0x8340: the UART's route to PA7, uart.c) */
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

const struct pst_pin pst_pins[PST_PINS] = {
    {"PB6 supply", 1, 6}, {"PA9 strobe", 0, 9}, {"PB5 latch", 1, 5}, {"PD13 clock", 2, 13}, {"PD15 data", 2, 15},
    {"PD0 motor", 2, 0}, {"PE10 motor", 3, 10}, {"PA3 motor", 0, 3}, {"PE11 motor", 3, 11}, {"PA7 paper", 0, 7}, {"PA6 therm", 0, 6},
};

/* ---- the only ways this file writes a pin register. Register and bit are checked when compiling; every use has a constant register, so
 * each one is a read, one constant mask and a write of a constant register in the image (check_disasm.py verifies that in the binary). */
#define PA9 0x200u
#define PA7 0x080u
#define PA6 0x040u
#define PB6 0x040u
#define IS_ONE_OF8(r, a, b, c, d, e, f, g, h) ((r) == (a) || (r) == (b) || (r) == (c) || (r) == (d) || (r) == (e) || (r) == (f) || (r) == (g) || (r) == (h))
#define BANK_A_CONFIG(r) IS_ONE_OF8(r, 0x8040u, 0x8080u, 0x80c0u, 0x8100u, 0x8140u, 0x81c0u, 0x8200u, 0x8380u)     /* never the level 0x8000 */
/* PA9: clear only, in the level, direction, pull, function and force registers of bank A */
#define pa9_clear(reg) do { _Static_assert(IS_ONE_OF8(reg, 0x8000u, 0x8040u, 0x8080u, 0x80c0u, 0x8100u, 0x8140u, 0x81c0u, 0x8200u), "PA9: bank A, clear only"); \
        apx_spr_write(reg, apx_spr_read(reg) & ~PA9); } while (0)
/* PA9: the one bit that is set, in 0x8380 (stock 0x02033040 -> 0x020285f8(group, mask, 1)) */
#define pa9_set_8380() apx_spr_write(0x8380u, apx_spr_read(0x8380u) | PA9)
/* PA6 and PA7: never the level register 0x8000 */
#define pa6_set(reg) do { _Static_assert((reg) == 0x8380u || (reg) == 0x8040u || (reg) == 0x8080u, "PA6: 8380, direction, pull-up"); \
        apx_spr_write(reg, apx_spr_read(reg) | PA6); } while (0)
#define pa6_clear(reg) do { _Static_assert((reg) == 0x8100u || (reg) == 0x8140u || (reg) == 0x81c0u || (reg) == 0x8200u || (reg) == 0x80c0u, "PA6: 8100, 8140, force, pull-down"); \
        apx_spr_write(reg, apx_spr_read(reg) & ~PA6); } while (0)
#define pa6_restore(reg, entry) do { _Static_assert(BANK_A_CONFIG(reg), "PA6: not the level register"); \
        apx_spr_write(reg, (apx_spr_read(reg) & ~PA6) | ((entry) & PA6)); } while (0)
#define pa7_set(reg) do { _Static_assert((reg) == 0x8380u || (reg) == 0x8040u, "PA7: 8380, direction (input)"); \
        apx_spr_write(reg, apx_spr_read(reg) | PA7); } while (0)
#define pa7_clear(reg) do { _Static_assert((reg) == 0x8100u || (reg) == 0x8140u || (reg) == 0x81c0u || (reg) == 0x8200u || (reg) == 0x8080u || (reg) == 0x80c0u, \
        "PA7: 8100, 8140, force, pulls"); apx_spr_write(reg, apx_spr_read(reg) & ~PA7); } while (0)
#define pa7_restore(reg, entry) do { _Static_assert(BANK_A_CONFIG(reg), "PA7: not the level register"); \
        apx_spr_write(reg, (apx_spr_read(reg) & ~PA7) | ((entry) & PA7)); } while (0)
/* PB6: the level register of bank B and nothing else */
#define pb6_low() apx_spr_write(0x8004u, apx_spr_read(0x8004u) & ~PB6)
/* pb6_high() is defined just before its single use in pst_window and undefined right after it. */

static inline uint32_t rd(uint32_t reg) { return apx_spr_read(reg); }
int pst_supply_high(void) { return (rd(0x8004) & PB6) != 0; }          /* stock gpio_read 0x020284e4: 0x8000 + 4 * group */
int pst_strobe_reads_high(void) { return (rd(0x8000) & PA9) != 0; }

/* ---- conditions for raising PB6, read only ---------------------------------------------------------------------------------------
 * What the stock firmware has set up when its print job raises PB6 (0x0204aef4), by its boot init 0x0204a9dc:
 *   PB6  gpio_configure(1, 64, 0, 0) + gpio_write(1, 64, 0) (0x0204aa48, 0x0204aa58): output, low. The job writes only its level.
 *   PD0  (3, 1), PE10 (4, 0x400), PA3 (0, 8), PE11 (4, 0x800): output, low (0x0204aa6c..0x0204aae8). The supply routine 0x0204a454 writes
 *        them low again before PB6; the job's own PB6 write (0x0204aef4) does not, it relies on them being low since the last job.
 *   PA9  stock leaves it HIGH (0x0204ab54) and a print job raises PB6 with it so; here it must be a low output (pst_strobe_low).
 * gpio_configure clears 0x8100, 0x8140, 0x81c0, 0x8200 and sets the pulls as asked (0x02033050..0x02033090). Here the same bits are
 * required: function bits (0x8100, 0x8140) and force-high clear, and for PB6 and PA9 the pull-up clear. */
static int output_low(uint32_t bank_offset, uint32_t mask, int no_pullup) {
    return !(rd(0x8000u + bank_offset) & mask) && !(rd(0x8040u + bank_offset) & mask) && !(rd(0x81c0u + bank_offset) & mask) &&
           !(rd(0x8100u + bank_offset) & mask) && !(rd(0x8140u + bank_offset) & mask) && (!no_pullup || !(rd(0x8080u + bank_offset) & mask));
}
unsigned pst_check(const char **why) {
    unsigned bad = 0;
    *why = "ok";
    if (!output_low(0x0c, 0x0001u, 0) || !output_low(0x10, 0x0400u, 0) || !output_low(0x00, 0x0008u, 0) || !output_low(0x10, 0x0800u, 0)) {
        bad |= PST_BAD_MOTOR; *why = "a motor phase (PD0 PE10 PA3 PE11) is not an output reading low";
    }
    if (!output_low(0x00, PA9, 1)) { bad |= PST_BAD_STROBE; *why = "PA9 (strobe) is not an output reading low"; }
    if (!output_low(0x04, PB6, 1)) { bad |= PST_BAD_SUPPLY; *why = "PB6 (supply) is not an output reading low"; }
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
    pa9_clear(0x81c0u);         /*    0x02033080 -> 0x02028718(0, 0x200, 0): force-high off */
    pa9_clear(0x8200u);         /*                                           force-low off */
    pa9_clear(0x8080u);         /*    0x02033090 -> 0x02028280(0, 0x200, 0): pull-up off */
    pa9_clear(0x80c0u);         /*                                           pull-down off */
    pa9_clear(0x8000u);         /* 3: 0x0204ab30 -> 0x0203324c -> 0x020283dc(0, 0x200, 0) */
}

/* Stock 0x02049a48..0x02049a64: gpio_configure(0, 64, 1, 1) = PA6 input with pull-up. */
__attribute__((noinline)) static void thermistor_pin_setup(void) {
    pa6_set(0x8380u);           /* 0x02033040 -> 0x020285f8(0, 0x40, 1) */
    pa6_clear(0x8100u);         /* 0x02033050 -> 0x02028568(0, 0x40, 0) */
    pa6_clear(0x8140u);         /* 0x02033060 -> 0x0202834c(0, 0x40, 0) */
    pa6_set(0x8040u);           /* 0x02033070 -> 0x020281dc(0, 0x40, 1): input */
    pa6_clear(0x81c0u);         /* 0x02033080 -> 0x02028718(0, 0x40, 0) */
    pa6_clear(0x8200u);
    pa6_set(0x8080u);           /* 0x02033090 -> 0x02028280(0, 0x40, 1): pull-up on */
    pa6_clear(0x80c0u);         /*                                       pull-down off */
}
/* Not stock (the stock firmware leaves PA6 as the read set it): PA6's bit back, pulls and force first, direction after. */
__attribute__((noinline)) static void thermistor_pin_restore(const struct pst_snapshot *entry) {
    pa6_restore(0x8080u, entry->pins[K_PULLUP][0]);
    pa6_restore(0x80c0u, entry->pins[K_PULLDOWN][0]);
    pa6_restore(0x81c0u, entry->pins[K_FORCE_HIGH][0]);
    pa6_restore(0x8200u, entry->pins[K_FORCE_LOW][0]);
    pa6_restore(0x8040u, entry->pins[K_DIR][0]);
    pa6_restore(0x8140u, entry->pins[K_8140][0]);
    pa6_restore(0x8100u, entry->pins[K_8100][0]);
    pa6_restore(0x8380u, entry->pins[K_8380][0]);
}
/* Stock 0x0204aee0, the first thing the gray print job does: gpio_configure(0, 128, 1, 0) = PA7 input, no pull. The SDK's UART had made it
 * an output with pull-up and its function bit 0x8100 set (uart.c line 24); clearing 0x8100 hands the pin from the UART to the GPIO. */
__attribute__((noinline)) static void paper_pin_setup(void) {
    pa7_set(0x8380u);           /* 0x02033040 -> 0x020285f8(0, 0x80, 1) */
    pa7_clear(0x8100u);         /* 0x02033050 -> 0x02028568(0, 0x80, 0) */
    pa7_clear(0x8140u);         /* 0x02033060 -> 0x0202834c(0, 0x80, 0) */
    pa7_set(0x8040u);           /* 0x02033070 -> 0x020281dc(0, 0x80, 1): input */
    pa7_clear(0x81c0u);         /* 0x02033080 -> 0x02028718(0, 0x80, 0) */
    pa7_clear(0x8200u);
    pa7_clear(0x8080u);         /* 0x02033090 -> 0x02028280(0, 0x80, 0): pull-up off */
    pa7_clear(0x80c0u);         /*                                       pull-down off */
}
/* Not stock (the stock job leaves PA7 an input; its LED ioctl 0x020022e4 at 0x0204b01c takes it next): PA7's bit back to the entry value,
 * pulls and force first, then the direction (back to an output, at the level the UART left in 0x8000), the function bit last. */
__attribute__((noinline)) static void paper_pin_restore(const struct pst_snapshot *entry) {
    pa7_restore(0x8080u, entry->pins[K_PULLUP][0]);
    pa7_restore(0x80c0u, entry->pins[K_PULLDOWN][0]);
    pa7_restore(0x81c0u, entry->pins[K_FORCE_HIGH][0]);
    pa7_restore(0x8200u, entry->pins[K_FORCE_LOW][0]);
    pa7_restore(0x8040u, entry->pins[K_DIR][0]);
    pa7_restore(0x8140u, entry->pins[K_8140][0]);
    pa7_restore(0x8100u, entry->pins[K_8100][0]);
    pa7_restore(0x8380u, entry->pins[K_8380][0]);
}
/* Stock 0x02049aec: gpio_read(0, 128) = 0x020284e4: (0x8000 & 0x80) != 0. 1 = no paper (the job returns 8, 0x0204af58..0x0204af64). */
static uint8_t paper_read(void) { return (rd(0x8000) & PA7) != 0; }

/* Stock 0x02049a68: adc_read(1) (0x02032c74), one conversion. Here through the SDK's ADC driver as in printer1 (same registers; at least one
 * 30 us tick between channel selection and start and between start and result). Every wait is bounded by `deadline` (reference ticks)
 * and by a pass count, so that it can never hold the supply-on window open. */
#define READ_PASSES 20000u
static int thermistor_read(uint16_t *value, uint32_t deadline) {
    uint32_t end = apx_ticks() + 328u;                          /* 10 ms */
    if ((int32_t)(end - deadline) > 0) end = deadline;
    unsigned passes = 0;
    int r;
    *value = 0xffff;
    while ((r = apx_adc_begin(APX_ADC_PRINTER, 1)) == 1) {      /* the key ladder's conversion is in flight; let it collect its result */
        if (apx_deadline_expired(end) || ++passes > READ_PASSES) return -1;
        apx_buttons_poll();
    }
    if (r) return -1;
    for (;;) {
        r = apx_adc_result(APX_ADC_PRINTER, value);
        if (r == 1) return 0;
        if (r < 0) return -2;                                  /* the driver's own 5 ms limit */
        if (apx_deadline_expired(end) || ++passes > READ_PASSES) {
            apx_adc_release(APX_ADC_PRINTER);                   /* cancels our conversion (adc.c) */
            apx_adc_acquire(APX_ADC_PRINTER);
            *value = 0xffff;
            return -3;
        }
    }
}
static void thermistor_series(uint16_t *values, int8_t *errors, unsigned count) {
    for (unsigned i = 0; i < count; ++i) errors[i] = (int8_t)thermistor_read(&values[i], apx_ticks() + 328u);
}

/* Stock 0x02049a74..0x02049ad8: l.sflesi r4,404 -> 8; 449 -> 7; 499 -> 6; 549 -> 5; 599 -> 4; 649 -> 3; 699 -> 2; 749 -> 1; else 0. */
const uint16_t pst_band_limit[8] = {404, 449, 499, 549, 599, 649, 699, 749};
unsigned pst_temperature_band(unsigned adc) {
    for (unsigned i = 0; i < 8; ++i) if (adc <= pst_band_limit[i]) return 8u - i;
    return 0;
}

/* ---- the window. The stock gray print job 0x0204ae8c, called from 0x0204bd60 after the I2C controller is switched off (0x0204bd14 ->
 * 0x02033304) and 13 interrupt sources are masked (0x0204bd34 -> 0x02049fe0(0)), does, up to its first decision:
 *   0x0204aee0  gpio_configure(0, 128, 1, 0)       PA7 input, no pull                           -> paper_pin_setup
 *   0x0204aef4  gpio_write(1, 64, 1)               PB6 HIGH                                     -> pb6_high
 *   0x0204af00  delay20(50)                                                                     -> pst_stock_delay20(50)
 *   0x0204af14  gpio_configure(3, 0x8000, 0, 0)    PD15 output, gpio_write(3, 0x8000, 0) low    -> NOT reproduced (PD15 not touched)
 *   0x0204af38  gpio_configure(3, 0x2000, 0, 0)    PD13 output, gpio_write(3, 0x2000, 0) low    -> NOT reproduced (PD13 not touched)
 *   0x0204af50  delay20(500)                                                                    -> pst_stock_delay20(500)
 *   0x0204af54  paper = gpio_read(0, 128)          1 -> return 8 via the supply-off path        -> paper_read
 *   0x0204af68  thermistor 0x02049a48              band 8 -> return 9 via the supply-off path   -> thermistor_read (PA6 set up earlier)
 *   0x0204af78  battery level from RAM 0x02083d25  (no measurement)                             -> not reproduced
 * and on every exit path 0x0204afe4: 0x0204a454(0) = motor phases low (0x0204a468..0x0204a4a4) then gpio_write(1, 64, 0) PB6 LOW
 * (0x0204a4d0), then again gpio_write(1, 64, 0) (0x0204b008).                                    -> pb6_low (twice); phases NOT written
 * Here: PST_READS_ON paper and thermistor readings instead of one each, then PB6 low. */
void pst_window(struct pst_window *w) {
    memset(w, 0, sizeof *w);
    pst_snapshot(&w->before);
    w->refused = pst_check(&w->why);
    if (w->refused) { pst_snapshot(&w->after); return; }       /* nothing written */

    apx_adc_acquire(APX_ADC_PRINTER);
    w->pins_set_up = 1;
    thermistor_pin_setup();                                    /* stock does this inside the window, at each read (0x02049a64) */
    thermistor_series(w->therm_before, w->therm_before_err, PST_READS_OFF);
    paper_pin_setup();                                         /* 0x0204aee0: UART output on PA7 stops here */
    w->paper_off = paper_read();

    w->refused = pst_check(&w->why);                           /* once more, immediately before */
    if (!w->refused) {
        apx_watchdog_start(PST_WINDOW_WATCHDOG, APX_WATCHDOG_MANUAL);   /* fed here; not fed again until PB6 is low */
        const uint32_t start = apx_ticks(), deadline = start + PST_WINDOW_CAP_TICKS;
#define pb6_high() apx_spr_write(0x8004u, apx_spr_read(0x8004u) | PB6)
        pb6_high();                                            /* 0x0204aef4: gpio_write(1, 64, 1) -> 0x020283dc: 0x8004 |= 0x40 */
#undef pb6_high
        w->ran = 1;
        w->t_on = start;
        pst_stock_delay20(50);                                 /* 0x0204af00 */
        pst_stock_delay20(500);                                /* 0x0204af50 */
        w->t_first_read = apx_ticks();
        for (unsigned i = 0; i < PST_READS_ON; ++i) {
            if (apx_deadline_expired(deadline)) { w->capped = 1; break; }
            w->paper_on[i] = paper_read();                     /* 0x0204af54 -> 0x02049aec */
            w->therm_on_err[i] = (int8_t)thermistor_read(&w->therm_on[i], deadline);      /* 0x0204af68 -> 0x02049a48 */
            w->reads_on = i + 1u;
        }
        w->t_last_read = apx_ticks();
        pst_snapshot(&w->during);
        pb6_low();                                             /* 0x0204a4d0: gpio_write(1, 64, 0) */
        pb6_low();                                             /* 0x0204b008: gpio_write(1, 64, 0) */
        w->t_off = apx_ticks();
        w->pb6_after_off = rd(0x8004) & PB6;
        apx_watchdog_start(5, APX_WATCHDOG_AUTOMATIC);         /* back to the SDK runtime's own setting (watchdog.c apx_watchdog_init) */
        w->paper_after = paper_read();
    }
    paper_pin_restore(&w->before);                             /* UART output on PA7 can resume */
    thermistor_series(w->therm_after, w->therm_after_err, PST_READS_OFF);
    thermistor_pin_restore(&w->before);
    apx_adc_release(APX_ADC_PRINTER);
    pst_snapshot(&w->after);
}
