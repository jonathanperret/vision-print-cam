/* Printer step 3 on the Vision Print Camera 211646: the register operations, each one copied from the stock firmware (RAM addresses in
 * re/mine.dis; flash offset = RAM - 0x01ffde00; regenerate the pieces with re/printer/dis.sh). Nothing here comes from the SDK's
 * printer.c (the Silvergear's), which is not built.
 *
 * What this file may write, and nothing else (check_disasm.py checks the built image, check_writes.py the emulator's trace):
 *   PB6 (head supply) bit 6 of 0x8004 (bank B level) only: set in ONE place (pst_feed, after pst_check), cleared. No other bank B
 *                     register, no other bit. Its direction is not written: the feed refuses to run unless PB6 is already an output.
 *   Motor phases      the LEVEL bit only, set or cleared: PD0 = 0x800c bit 0, PE10 = 0x8010 bit 10, PA3 = 0x8000 bit 3, PE11 = 0x8010
 *                     bit 11, through phase_set/phase_clear and nowhere else than motor_half_step and motor_all_off. Their directions are
 *                     not written: the feed refuses unless all four are found low outputs.
 *   PA9 (strobe)      bit 9 CLEARED in 0x8000 level, 0x8040 direction, 0x8080 pull-up, 0x80c0 pull-down, 0x8100, 0x8140, 0x81c0 force-high,
 *                     0x8200 force-low; bit 9 SET in 0x8380 only. No macro below can set bit 9 of the level, pull-up or force-high register.
 *   PA7 (paper)       bit 7 as stock gpio_configure(0, 128, 1, 0) sets it (input, no pull), then back to its entry value.
 *   PA6 (thermistor)  bit 6 as stock gpio_configure(0, 64, 1, 1) sets it (input, pull-up), then back to its entry value.
 *                     Neither is set or cleared in the level register 0x8000: PA3's and PA9's read-modify-writes of 0x8000 write their bits
 *                     back as read (while they are inputs that is the pad level, as in the stock feed routine's own writes of 0x8000).
 * Every pin write is a read-modify-write of one constant bit of one constant register. In banks D and E only the level bits of PD0, PE10
 * and PE11 are written; the latch PB5, the head clock PD13 and data PD15 are never written. The ADC is used through the SDK's driver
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
/* Motor phases (stock 0x0204a454: gpio_write(3, 1, 0), (4, 1024, 0), (0, 8, 0), (4, 2048, 0); group 0..4 = banks A..E, level register
 * 0x8000 + 4 * group). Each phase is one (register, bit) pair; any other pair is a compile error. */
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
/* pb6_high() is defined just before its single use in pst_feed and undefined right after it. */

static inline uint32_t rd(uint32_t reg) { return apx_spr_read(reg); }
int pst_supply_high(void) { return (rd(0x8004) & PB6) != 0; }          /* stock gpio_read 0x020284e4: 0x8000 + 4 * group */
int pst_strobe_reads_high(void) { return (rd(0x8000) & PA9) != 0; }
unsigned pst_phases_now(void) {
    return ((rd(PD0_REG) & PD0_BIT) ? 1u : 0u) | ((rd(PE10_REG) & PE10_BIT) ? 2u : 0u) | ((rd(PA3_REG) & PA3_BIT) ? 4u : 0u) | ((rd(PE11_REG) & PE11_BIT) ? 8u : 0u);
}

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
    if (!output_low(0x0c, PD0_BIT, 0) || !output_low(0x10, PE10_BIT, 0) || !output_low(0x00, PA3_BIT, 0) || !output_low(0x10, PE11_BIT, 0)) {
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

/* ---- the motor --------------------------------------------------------------------------------------------------------------------
 * Stock feed routine 0x0204a75c, read instruction by instruction (registers: 0x800c bank D level, 0x8010 bank E level, 0x8000 bank A
 * level). It makes four half-steps per call, each = four read-modify-writes in the order PD0, PE10, PA3, PE11 followed by delay500(50),
 * and alternates between the two halves of an eight-entry cycle with the byte at RAM 0x02082e81 (0 -> first half, then set to 1;
 * 1 -> second half, then set to 0):
 *   index  PD0 PE10 PA3 PE11   stock writes
 *     0     1   0    1   0     0x0204a794..0x0204a7cc   delay500(50) 0x0204a7d4
 *     1     0   0    1   0     0x0204a7d8..0x0204a810   0x0204a818
 *     2     0   1    1   0     0x0204a81c..0x0204a850   0x0204a858
 *     3     0   1    0   0     0x0204a85c..0x0204a898   0x0204a89c, flag := 1 (0x0204a8a0, 0x0204a9bc)
 *     4     0   1    0   1     0x0204a8a8..0x0204a8e0   0x0204a8e8   (the PD0 value is the 0x800c read at 0x0204a788)
 *     5     0   0    0   1     0x0204a8ec..0x0204a924   0x0204a92c
 *     6     1   0    0   1     0x0204a930..0x0204a964   0x0204a96c
 *     7     1   0    0   0     0x0204a970..0x0204a9ac   0x0204a9b0, flag := 0 (0x0204a9b4, 0x0204a9bc)
 * The print loop's routine 0x0204a4e8 (one half-step at passes 0, 16, 32, 48 of a line, delay500(20) each, flag byte 0x02082e82) walks
 * the same eight entries in the same order, so this order is the one that moves the paper out (inference: the stock feeds it after every
 * print, 0x0204afb8). Bit 0 PD0, bit 1 PE10, bit 2 PA3, bit 3 PE11: */
const uint8_t pst_half_step_table[8] = {0x5, 0x4, 0x6, 0x2, 0xa, 0x8, 0x9, 0x1};
/* Mirror of the stock byte 0x02082e81 (in the stock image's zeroed memory, inference: 0 after boot): 0 or 4 = table index of the next
 * call's first half-step. Kept across presses as stock keeps its byte across jobs. */
static uint8_t motor_next_index;

/* One half-step: the four writes in stock order (e.g. 0x0204a794..0x0204a7cc), every phase written each time as stock does. */
__attribute__((noinline)) static void motor_half_step(unsigned pattern) {
    if (pattern & 1u) phase_set(PD0_REG, PD0_BIT); else phase_clear(PD0_REG, PD0_BIT);
    if (pattern & 2u) phase_set(PE10_REG, PE10_BIT); else phase_clear(PE10_REG, PE10_BIT);
    if (pattern & 4u) phase_set(PA3_REG, PA3_BIT); else phase_clear(PA3_REG, PA3_BIT);
    if (pattern & 8u) phase_set(PE11_REG, PE11_BIT); else phase_clear(PE11_REG, PE11_BIT);
}
/* Stock 0x0204a454, first part (0x0204a468..0x0204a4a4): gpio_write(3, 1, 0), gpio_write(4, 1024, 0), gpio_write(0, 8, 0),
 * gpio_write(4, 2048, 0): all four phases low, in that order. */
__attribute__((noinline)) static void motor_all_off(void) {
    phase_clear(PD0_REG, PD0_BIT);
    phase_clear(PE10_REG, PE10_BIT);
    phase_clear(PA3_REG, PA3_BIT);
    phase_clear(PE11_REG, PE11_BIT);
}
/* Stock 0x0204a75c: four half-steps of one half of the cycle, delay500(50) after each. */
__attribute__((noinline)) static unsigned motor_four_half_steps(void) {
    const unsigned first = motor_next_index & 4u;
    for (unsigned i = 0; i < 4u; ++i) {
        motor_half_step(pst_half_step_table[first + i]);
        pst_stock_delay500(PST_HALF_STEP_UNITS);
    }
    motor_next_index = (uint8_t)(first ^ 4u);
    return 4u;
}

const char *const pst_outcome_name[] = {"not run", "refused (pins)", "refused: no paper", "refused: too hot (band 8)", "fed",
                                        "stopped: paper ran out", "stopped: motion cap reached"};

/* ---- one feed. The stock gray print job 0x0204ae8c, called from 0x0204bd60 after the I2C controller is switched off (0x0204bd14 ->
 * 0x02033304) and 13 interrupt sources are masked (0x0204bd34 -> 0x02049fe0(0)):
 *   0x0204aee0  gpio_configure(0, 128, 1, 0)       PA7 input, no pull                           -> paper_pin_setup
 *   0x0204aef4  gpio_write(1, 64, 1)               PB6 HIGH                                     -> pb6_high
 *   0x0204af00  delay20(50)                                                                     -> pst_stock_delay20(50)
 *   0x0204af14  PD15, 0x0204af38 PD13: outputs, low                                             -> NOT reproduced (not touched)
 *   0x0204af50  delay20(500)                                                                    -> pst_stock_delay20(500)
 *   0x0204af54  paper = gpio_read(0, 128)          1 -> return 8 via 0x0204afe4                 -> paper_read; refuse
 *   0x0204af68  thermistor 0x02049a48              band 8 -> return 9 via 0x0204afe4            -> thermistor_read; refuse
 *   0x0204af78  battery level from RAM 0x02083d25  1 -> return 11                               -> not reproduced
 *   0x0204af8c  0x0204a454(1): phases low (0x0204a468..0x0204a4a4), gpio_write(1, 64, 1) (0x0204a4bc), delay500(20) (0x0204a4c4)
 *                                                                                               -> motor_all_off, (PB6 already high), delay500(20)
 *   0x0204afa8  print (0x0204ab68)                                                              -> NOT reproduced: nothing is printed
 *   0x0204afb8  feed: 40 x { 0x0204a75c, delay500(120), 0x0204a75c, delay500(120) } = 80 lines -> `lines` x { motor_four_half_steps,
 *                                                                                                  delay500(120) }, paper read after each
 *   0x0204afe4  every exit: 0x0204a454(0) = phases low, gpio_write(1, 64, 0) PB6 low (0x0204a4d0); again PB6 low (0x0204b008)
 *                                                                                               -> motor_all_off, pb6_low, pb6_low
 */
void pst_feed(struct pst_feed *f, unsigned lines) {
    memset(f, 0, sizeof *f);
    if (lines > PST_LINES_MAX) lines = PST_LINES_MAX;
    f->asked = lines;
    f->outcome = PST_NOT_RUN;
    pst_snapshot(&f->before);
    f->refused = pst_check(&f->why);
    if (f->refused) { f->outcome = PST_REFUSED_PINS; pst_snapshot(&f->after); return; }     /* nothing written */

    apx_adc_acquire(APX_ADC_PRINTER);
    f->pins_set_up = 1;
    thermistor_pin_setup();
    thermistor_series(f->therm_before, f->therm_before_err, PST_READS_OFF);
    paper_pin_setup();                                         /* 0x0204aee0: UART output on PA7 stops here */
    f->paper_off = paper_read();

    f->refused = pst_check(&f->why);                           /* once more, immediately before */
    if (f->refused) f->outcome = PST_REFUSED_PINS;
    else {
        apx_watchdog_start(PST_WINDOW_WATCHDOG, APX_WATCHDOG_MANUAL);   /* fed here, then once per line, never after PB6 is low */
        f->watchdog_feeds = 1;
        const uint32_t start = apx_ticks(), supply_deadline = start + PST_SUPPLY_CAP_TICKS;
#define pb6_high() apx_spr_write(0x8004u, apx_spr_read(0x8004u) | PB6)
        pb6_high();                                            /* 0x0204aef4: gpio_write(1, 64, 1) -> 0x020283dc: 0x8004 |= 0x40 */
#undef pb6_high
        f->supply_raised = 1;
        f->t_on = start;
        pst_stock_delay20(50);                                 /* 0x0204af00 */
        pst_stock_delay20(500);                                /* 0x0204af50 */
        f->paper_on = paper_read();                            /* 0x0204af54 -> 0x02049aec */
        f->therm_on = 0xffff; f->therm_on_err = -9;
        if (f->paper_on) f->outcome = PST_REFUSED_NO_PAPER;    /* 0x0204af60: return 8 */
        else {
            f->therm_on_err = (int8_t)thermistor_read(&f->therm_on, supply_deadline);     /* 0x0204af68 -> 0x02049a48 */
            f->therm_band = f->therm_on_err ? 8u : pst_temperature_band(f->therm_on);    /* a failed read counts as too hot */
            if (f->therm_band == 8u) f->outcome = PST_REFUSED_HOT;                       /* 0x0204af70: return 9 */
        }
        if (f->outcome == PST_NOT_RUN) {
            motor_all_off();                                   /* 0x0204af8c -> 0x0204a454(1): phases low ... */
            pst_stock_delay500(PST_SUPPLY_SETTLE_UNITS);       /* ... PB6 high (already), delay500(20) (0x0204a4c4) */
            const uint32_t motion_deadline = apx_ticks() + PST_MOTION_CAP_TICKS;
            f->first_index = motor_next_index;
            f->t_motion_start = apx_ticks();
            f->outcome = PST_FED;
            for (unsigned line = 0; line < lines && line < PST_LINES_MAX; ++line) {
                if (apx_deadline_expired(motion_deadline) || apx_deadline_expired(supply_deadline)) { f->outcome = PST_CAPPED; break; }
                f->half_steps += motor_four_half_steps();     /* 0x0204afbc / 0x0204afcc -> 0x0204a75c */
                pst_stock_delay500(PST_LINE_PAUSE_UNITS);      /* 0x0204afc8 / 0x0204afd8: delay500(120), last phase held */
                f->lines = line + 1u;
                apx_watchdog_feed();                           /* the stock print loop feeds once per half-line (0x0204ae18) */
                ++f->watchdog_feeds;
                const uint8_t paper = paper_read();            /* not stock in the feed; stock checks every half-line while printing (0x0204ae1c) */
                if (line < PST_LINE_LOG) f->paper_line[line] = paper;
                if (paper) { f->outcome = PST_PAPER_OUT; break; }
            }
            f->t_motion_end = apx_ticks();
            f->next_index = motor_next_index;
        }
        f->paper_end = paper_read();
        pst_snapshot(&f->during);                              /* the last phase still held (or all low if nothing moved) */
        motor_all_off();                                       /* 0x0204afe8 -> 0x0204a454(0): phases low (0x0204a468..0x0204a4a4) */
        f->phases_after_off = pst_phases_now();
        pb6_low();                                             /* 0x0204a4d0: gpio_write(1, 64, 0) */
        pb6_low();                                             /* 0x0204b008: gpio_write(1, 64, 0) */
        f->t_off = apx_ticks();
        f->pb6_after_off = rd(0x8004) & PB6;
        apx_watchdog_start(5, APX_WATCHDOG_AUTOMATIC);         /* back to the SDK runtime's own setting (watchdog.c apx_watchdog_init) */
        f->paper_after = paper_read();
    }
    paper_pin_restore(&f->before);                             /* UART output on PA7 can resume */
    thermistor_series(f->therm_after, f->therm_after_err, PST_READS_OFF);
    thermistor_pin_restore(&f->before);
    apx_adc_release(APX_ADC_PRINTER);
    pst_snapshot(&f->after);
}
