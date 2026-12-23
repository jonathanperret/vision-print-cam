/* Sensor wake-up, ID read and register table of the Vision Print Camera 211646, register write by register write as the stock firmware
 * does it. Copied from sensorid/sensor_stock.c (run on the camera 2026-12-20) and extended for the preview image: MCLK at the profile's
 * clock, 0x8868 selector 0, register writes, the ID 39 table. The additions are marked "preview:".
 *
 * Every function names the stock routine it copies (RAM address in re/stock-211646.dis; flash offset = RAM - 0x01ffde00). The quoted stock
 * instructions are in re/sensor/sensorid.md and sensorid/stock-listing.txt. Nothing here is taken from the SDK's camera.c (its Action Vision path pulses PD0, a motor phase here).
 *
 * Pins this file may write: bank D bits 1..15 only (PD1 power-down, PD2..PD12 and PD14 sensor data/sync, PD10 MCLK, PD13/PD15 I2C).
 * Bank D bit 0 (PD0, motor phase) and banks A, B, C, E are never written: pin_set()/pin_clear()/restore_pins() do not compile for
 * anything else, and check_disasm.py checks the built image.
 */
#include <appotech/soc.h>
#include "sensor_stock.h"
#define STK39_TABLE
#include "stock_tables.inc"

/* Stock record bytes +64..+71 at flash 0x7ec94 + 72*n: id, write address, read address, address bytes (1), data bytes (1), -, id register (16 bit).
 *   3a dc dd 01 01 00 fc 00 / 35 78 79 01 01 00 f1 00 / 20 dc dd 01 01 00 fc 00 / 39 42 43 01 01 00 01 00 */
const struct stk_profile stk_profiles[STK_PROFILES] = {
    {0x3a, 0xdc, 0xdd, 0xfc}, {0x35, 0x78, 0x79, 0xf1}, {0x20, 0xdc, 0xdd, 0xfc}, {0x39, 0x42, 0x43, 0x01},
};

const uint16_t stk_regs[STK_REGS] = {
    0x8868,                                           /* analog/LDO control: selector 1 = bit 12 + code in 11:7 */
    0x8348,                                           /* pin mux: selector 15 = bits 11:10 (MCLK), selector 18 = bits 2:0 (I2C) */
    0x8850, 0x8848, 0x884c,                           /* MCLK clock: reset/enable bit 26, source bit 5, divider bits 12:8 */
    0x9090, 0x9094, 0x90a0, 0x90a4, 0x9098,           /* I2C controller: divider, enable bit 7, command, status, data in */
    0x800c, 0x804c, 0x808c, 0x80cc, 0x810c, 0x814c, 0x81cc, 0x820c, 0x838c,   /* bank D pin registers */
    0x8004, 0x8044,                                   /* bank B level and direction: READ ONLY here (PB6 = head supply) */
};
void stk_snapshot(uint32_t values[STK_REGS]) { for (unsigned i = 0; i < STK_REGS; ++i) values[i] = apx_spr_read(stk_regs[i]); }

/* The only ways this file writes a pin register. Checked when compiling: reg is a bank D register (0x8000..0x833c or 0x8380..0x83bc,
 * group field 3) and bits is within 0xfffe, so PD0 and the other banks cannot be named by mistake. Every use has constant arguments, so
 * each one is a read, a constant mask and a write of a constant register in the image (check_disasm.py verifies that in the binary). */
#define PIN_OK(reg, bits) ((((reg) >= 0x8000u && (reg) <= 0x833cu) || ((reg) >= 0x8380u && (reg) <= 0x83bcu)) && (((reg) >> 2) & 15u) == 3u && \
                           (bits) != 0 && !((bits) & ~0xfffeu))
#define pin_set(reg, bits)   do { _Static_assert(PIN_OK(reg, bits), "bank D bits 1..15 only"); apx_spr_write(reg, apx_spr_read(reg) | (uint32_t)(bits)); } while (0)
#define pin_clear(reg, bits) do { _Static_assert(PIN_OK(reg, bits), "bank D bits 1..15 only"); apx_spr_write(reg, apx_spr_read(reg) & ~(uint32_t)(bits)); } while (0)
#define restore_pins(reg, mask, entry) do { _Static_assert(PIN_OK(reg, mask), "bank D bits 1..15 only"); \
        apx_spr_write(reg, (apx_spr_read(reg) & ~(uint32_t)(mask)) | ((entry) & (uint32_t)(mask))); } while (0)

/* Stock delay_ms 0x020272d8 is a busy loop (16000 iterations per ms by the vendor's constant). Here: the SDK's timer delay, which feeds the
 * watchdog and keeps USB served; it never returns early, so every stock delay is at least as long. */
static void delay_ms(unsigned ms) { apx_delay_ms(ms); }

int stk_printer_supply_high(void) { return (apx_spr_read(0x8004) & 0x40u) != 0; }   /* stock gpio_read 0x020284e4 reads 0x8000+4*group */

/* ---- 0x8868, selector 1 (stock 0x020275f0, case 1 at 0x02027654) -------------------------------------------------------------- */
static void ldo1(int on) {
    uint32_t v = apx_spr_read(0x8868);
    if (on) v = (v & ~0xf80u) | (20u << 7) | 0x1000u;      /* 0x02027660..0x02027670, code 20 from the callers */
    else    v &= ~0x1000u;                                 /* 0x02027678: AND with ~0x1000 */
    apx_spr_write(0x8868, v);                              /* 0x020276f0 / 0x0202771c */
}

/* preview: selector 0 (stock 0x020275f0, case 0 at 0x0202762c): bits 4:0 = code, bit 5 = on. The camera had 0x2e here when sensorid started
 * (code 14 on: what the stock firmware leaves after matching ID 39), so this write is expected to change nothing. */
static void ldo0_on_id39(void) {
    uint32_t v = apx_spr_read(0x8868);
    v = (v & ~0x1fu) | 0x20u | STK39_SEL0_CODE;            /* 0x02027638..0x02027644, then 0x020276ec */
    apx_spr_write(0x8868, v);                              /* 0x020276f0 */
}

/* Selector 0 on, code 16, unless it is on already: what the stock firmware does once at boot (0x02027ae8: 0x020275f0(0, 16, 1)), long before
 * its probe. An image started in RAM finds it on and this writes nothing; one started from the flash finds it off, and the sensors did not
 * answer there until it was on (Julien Dorra's report, 2026-12-23; that the sensors depend on it is inferred). */
static void ldo0_on_if_off(void) {
    uint32_t v = apx_spr_read(0x8868);
    if (!(v & 0x20u)) apx_spr_write(0x8868, (v & ~0x1fu) | 0x20u | 16u);
}

/* ---- pin mux (stock 0x02027f98) -------------------------------------------------------------------------------------------------- */
static void mux_mclk(void) { apx_spr_write(0x8348, (apx_spr_read(0x8348) & ~0xc00u) | (2u << 10)); }   /* selector 15, value 2: 0x02028168 */
static void mux_i2c(unsigned value) { apx_spr_write(0x8348, (apx_spr_read(0x8348) & ~7u) | (value & 7u)); } /* selector 18: 0x020281b0 */

/* ---- PD1 (stock gpio_configure 0x0203300c with input = 0, pull = 0, then gpio_write 0x02033238) ---------------------------------- */
static void pd1_configure_output(void) {
    pin_set(0x838c, 2);        /* 0x02033040 -> 0x020285f8(3, 2, 1) */
    pin_clear(0x810c, 2);      /* 0x02033050 -> 0x02028568(3, 2, 0) */
    pin_clear(0x814c, 2);      /* 0x02033060 -> 0x0202834c(3, 2, 0) */
    pin_clear(0x804c, 2);      /* 0x02033070 -> 0x020281dc(3, 2, 0): output */
    pin_clear(0x81cc, 2);      /* 0x02033080 -> 0x02028718(3, 2, 0): first register */
    pin_clear(0x820c, 2);      /*                                    second register */
    pin_clear(0x808c, 2);      /* 0x02033090 -> 0x02028280(3, 2, 0): pull-up off */
    pin_clear(0x80cc, 2);      /*                                    pull-down off */
}
static void pd1_write(int high) { if (high) pin_set(0x800c, 2); else pin_clear(0x800c, 2); }   /* 0x0203324c -> 0x020283dc(3, 2, level) */

/* ---- selection (stock 0x02049048) ---------------------------------------------------------------------------------------------- */
void stk_select(unsigned index) {
    ldo0_on_if_off();                 /* the stock boot, 0x02027ae8; the first ID read comes at least 190 ms later */
    if (index == 0) {                 /* 0x02049110..0x02049178 */
        ldo1(1);                      /* 0x0204911c */
        delay_ms(50);                 /* 0x02049124 */
        pd1_configure_output();       /* 0x02049138 */
        pd1_write(0);                 /* 0x02049148 */
        delay_ms(50);                 /* 0x02049150 */
        pd1_write(1);                 /* 0x02049160 */
        delay_ms(20);                 /* 0x02049168 */
        pd1_write(0);                 /* 0x02049178 */
    } else {                          /* 0x020490a0..0x02049108 */
        pd1_configure_output();       /* 0x020490b0 */
        pd1_write(1);                 /* 0x020490c0 */
        delay_ms(50);                 /* 0x020490c8 */
        ldo1(0);                      /* 0x020490d8 */
        delay_ms(50);                 /* 0x020490e0 */
        ldo1(1);                      /* 0x020490f0 */
        delay_ms(20);                 /* 0x020490f8 */
        ldo1(0);                      /* 0x02049108 */
    }
}

/* ---- I2C controller primitives (stock 0x0202b68c..0x0202b7d4), with the waits bounded ---------------------------------------------- */
#define I2C_WAIT_TICKS 99u            /* about 3 ms; one byte at 200 kHz takes 45 us. The stock loops wait for ever. */
static int wait_done(struct stk_phase *phase) {
    uint32_t end = apx_ticks() + I2C_WAIT_TICKS, status;
    while (!((status = apx_spr_read(0x90a4)) & 1u)) {                 /* 0x0202b6bc / 0x0202b758 / 0x0202b7a0 */
        if (apx_deadline_expired(end)) { phase->result = STK_TIMEOUT; phase->status = (uint8_t)status; return -1; }
    }
    apx_spr_write(0x90a0, apx_spr_read(0x90a0) | 1u);                 /* 0x0202b6d0..d8 / 0x0202b76c..74 / 0x0202b7b4..bc */
    phase->status = (uint8_t)apx_spr_read(0x90a4);                    /* 0x0202b6f4: read after the acknowledge of "done" */
    phase->result = (phase->status & 0x80u) ? STK_NACK : STK_ACK;     /* 0x0202b6fc..0x0202b708: ack = !(status bit 7) */
    return 0;
}
static void bus_start(void) { apx_spr_write(0x90a0, 0x80); }                                   /* 0x0202b68c */
static int bus_stop(struct stk_phase *phase) { apx_spr_write(0x90a0, 0x40); return wait_done(phase); }   /* 0x0202b6a8 */
static int bus_send(unsigned byte, struct stk_phase *phase) {                                  /* 0x0202b734 then 0x0202b6e8 */
    apx_spr_write(0x909c, byte & 255u);
    apx_spr_write(0x90a0, apx_spr_read(0x90a0) | 0x10u);
    return wait_done(phase);
}
static int bus_receive(struct stk_phase *phase, uint8_t *value) {                              /* 0x0202b784 */
    apx_spr_write(0x90a0, apx_spr_read(0x90a0) | 0x28u);
    if (wait_done(phase)) return -1;
    *value = (uint8_t)apx_spr_read(0x9098);
    return 0;
}

/* ---- MCLK (stock 0x0202f428, reached through 0x02032cd0). A macro so that the divider is a constant at every use. */
#define MCLK(hz) do { \
    apx_spr_write(0x8850, apx_spr_read(0x8850) & ~0x04000000u);   /* 0x0202f440..54 */ \
    apx_spr_write(0x8850, apx_spr_read(0x8850) | 0x04000000u);    /* 0x0202f458..64 */ \
    mux_mclk();                                                   /* 0x0202f46c: 0x02027f98(15, 2) */ \
    pin_set(0x810c, 0x0400);                                      /* 0x0202f47c: 0x02028568(3, 0x400, 1) */ \
    pin_clear(0x804c, 0x0400);                                    /* 0x0202f48c: 0x020281dc(3, 0x400, 0) */ \
    apx_spr_write(0x8848, apx_spr_read(0x8848) & ~0x20u);         /* 0x0202f498..a4 */ \
    apx_spr_write(0x884c, apx_spr_read(0x884c) & ~0x1f00u);       /* 0x0202f4ac..b4 */ \
    apx_spr_write(0x884c, apx_spr_read(0x884c) | ((288000000u / (hz) - 1u) << 8));   /* 0x0202f4b8..d4: 0x112a8800 / hz - 1 */ \
} while (0)

/* preview: the DVP pins alone (stock 0x0202f3a4), as the DVP set-up 0x0203a528 calls them again through 0x0202f3fc */
void stk_dvp_pins(void) {
    mux_mclk();                                               /* 0x0202f3b8: 0x02027f98(15, 2) */
    pin_clear(0x804c, 0x0400);                                /* 0x0202f3c8: PD10 output */
    pin_set(0x804c, 0x5bfc);                                  /* 0x0202f3d8: PD2..9, 11, 12, 14 inputs */
    pin_set(0x810c, 0x5ffc);                                  /* 0x0202f3e8 */
}
/* preview: MCLK at the ID 39 profile's clock, 24 MHz: divider field 11 (stock 0x02049420 and again 0x020495d8, config word 1) */
void stk_mclk_id39(void) { MCLK(STK39_MCLK_HZ); }

/* ---- common part of the stock init, 0x0204917c..0x0204919c --------------------------------------------------------------------- */
void stk_bus_setup(struct stk_phase *first_stop) {
    delay_ms(50);                                             /* 0x02049184 */
    stk_dvp_pins();                                           /* 0x02049188: 0x0202f3a4 */
    /* MCLK, 0x02032cd0(16000000) -> 0x0202f428 */
    MCLK(16000000u);                                          /* divider field 17 */
    /* I2C, 0x020332d8 -> 0x0202b588(200000) then 0x0202b6a8 */
    mux_i2c(3);                                               /* 0x0202b5a4: 0x02027f98(18, 3) */
    pin_set(0x838c, 0xa000);                                  /* 0x0202b5b4: 0x020285f8(3, 0xa000, 1) */
    pin_set(0x810c, 0xa000);                                  /* 0x0202b5c4: 0x02028568(3, 0xa000, 1) */
    pin_set(0x800c, 0xa000);                                  /* 0x0202b5d4: 0x020283dc(3, 0xa000, 1) */
    pin_clear(0x804c, 0x2000);                                /* 0x0202b5e4: 0x020281dc(3, 0x2000, 0): PD13 output */
    pin_set(0x804c, 0x8000);                                  /* 0x0202b5f4: 0x020281dc(3, 0x8000, 1): PD15 input */
    pin_set(0x808c, 0xa000);                                  /* 0x0202b604: 0x02028280(3, 0xa000, 1): pull-up on */
    pin_clear(0x80cc, 0xa000);                                /*                                       pull-down off */
    apx_spr_write(0x9090, 144000000u / (5u * 200000u) - 1u);  /* 0x0202b608..20: 0x08954400 / (5 * hz) - 1 = 143 */
    apx_spr_write(0x9094, apx_spr_read(0x9094) | 0x80u);      /* 0x0202b624..30 */
    (void)bus_stop(first_stop);                               /* 0x020332f0: 0x0202b6a8 */
}

/* ---- one ID read as the stock probe loop does it ------------------------------------------------------------------------------- */
/* 0x0204930c: delay 20 ms; 0x0204931c: 0x02047be0 -> 0x02033538(write address, register, buffer, 1). The stock code ignores every
 * acknowledge bit and goes on; so does this, but a timeout ends the transaction with a STOP. No page-select write: the only one in the
 * loop (0x02049254..0x02049298, register fc = 16) is for a profile with id c0, write address 62 and id register 0, which this flash
 * does not have. */
void stk_id_read(const struct stk_profile *p, struct stk_id_read *out) {
    static const struct stk_phase skipped = {STK_SKIPPED, 0};
    out->address_w = out->reg = out->stop1 = out->address_r = out->data = out->stop2 = skipped; out->value = 0;
    delay_ms(20);                                             /* 0x02049314 */
    bus_start();                                              /* 0x0203358c */
    if (bus_send(p->write_address, &out->address_w)) goto abort;     /* 0x02033594, 0x02033598 */
    if (bus_send(p->id_register, &out->reg)) goto abort;             /* 0x020335a0, 0x020335a4 */
    if (bus_stop(&out->stop1)) goto abort;                           /* 0x020335a8 */
    bus_start();                                                     /* 0x020335ac */
    if (bus_send(p->write_address | 1u, &out->address_r)) goto abort;/* 0x020335b0..b8: address OR 1 */
    if (bus_receive(&out->data, &out->value)) goto abort;            /* 0x020335c4 */
    (void)bus_stop(&out->stop2);                                     /* 0x020335dc */
    return;
abort:
    { struct stk_phase ignored; (void)bus_stop(&ignored); }
}

/* preview: one register write as the stock firmware does it: 0x02047b64 -> 0x02033478(write address, register, &value, 1):
 * START 0x020334cc, address 0x020334d4, register 0x020334e0, value 0x020334fc, STOP 0x0203350c. The stock code ignores the acknowledge
 * bits (0x0202b6e8 is called and its result dropped); here a missing acknowledge or a timeout ends the transaction with a STOP and is
 * returned. Returns STK_ACK, STK_NACK or STK_TIMEOUT. */
unsigned stk_reg_write(unsigned write_address, unsigned reg, unsigned value) {
    struct stk_phase phase, stop;
    unsigned result = STK_ACK;
    bus_start();
    if (bus_send(write_address, &phase) || phase.result != STK_ACK) result = phase.result;
    else if (bus_send(reg, &phase) || phase.result != STK_ACK) result = phase.result;
    else if (bus_send(value, &phase) || phase.result != STK_ACK) result = phase.result;
    if (bus_stop(&stop) && result == STK_ACK) result = STK_TIMEOUT;
    return result;
}

/* preview: what the stock init does after the ID matched, 0x020493f4..0x020494bc, for the ID 39 profile (flash record 0x7ed6c):
 * 1 ms; selector 0 on with the config's byte 44 (0x0e); 1 ms; MCLK from config word 1 (24 MHz); the register table pair by pair with
 * 10 ms after the first. Stops at the first pair that is not acknowledged (the stock loop goes on regardless).
 * Returns the number of pairs written; *result is the result of the last one. */
unsigned stk_program_id39(unsigned *result) {
    unsigned n;
    delay_ms(1);                                              /* 0x020493f8 */
    ldo0_on_id39();                                           /* 0x0204940c: 0x020275f0(0, config byte 44, 1) */
    delay_ms(1);                                              /* 0x02049414 */
    stk_mclk_id39();                                          /* 0x02049420: 0x02032cd0(config word 1) */
    *result = STK_ACK;
    for (n = 0; n < STK39_PAIRS; ++n) {                       /* 0x02049478..0x020494bc */
        *result = stk_reg_write(0x42, stk39_table[n][0], stk39_table[n][1]);   /* 0x02049494: 0x02047b64 */
        if (*result != STK_ACK) break;
        if (n == 0) delay_ms(10);                             /* 0x020494a4 */
        else if ((n & 15u) == 0) { apx_maintenance(); apx_delay_service(); }   /* not stock: watchdog and USB during the 0.1 s the table takes */
    }
    return n;
}
unsigned stk_id39_pairs(void) { return STK39_PAIRS; }

/* preview: the ID 39 orientation callback, stock 0x020496f4 (config +84), called by the sensor switch at 0x0204962c with the sensor index:
 * register 31 = 07 for index 0, 03 for index 1. Page 0 is selected: the table ends with fd 00 (gen_tables.py checks it). */
unsigned stk_orientation_id39(unsigned index) { return stk_reg_write(0x42, 0x31, index == 0 ? 0x07 : 0x03); }   /* 0x02049708..0x02049724 */

/* preview: the "no colour effect" branch of the stock effect routine 0x02047e74 for ID 39 (0x02048cd4..0x02048d44, then 0x02048f94),
 * which the sensor switch calls last (0x02049644) with the user's effect setting: fd = 01, 47 = 00, 48 = 00, 49 = 00.
 * It leaves page 1 selected, as the stock firmware does. Returns the first result that is not an acknowledge. */
unsigned stk_effect_none_id39(void) {
    static const uint8_t writes[4][2] = {{0xfd, 0x01}, {0x47, 0x00}, {0x48, 0x00}, {0x49, 0x00}};
    for (unsigned n = 0; n < 4; ++n) {
        unsigned result = stk_reg_write(0x42, writes[n][0], writes[n][1]);
        if (result != STK_ACK) return result;
    }
    return STK_ACK;
}

/* Not in the stock firmware: is anything answering at this address? START, address (write), STOP. */
void stk_address_scan(unsigned write_address, struct stk_scan *out) {
    static const struct stk_phase skipped = {STK_SKIPPED, 0};
    out->address_w = out->stop = skipped;
    bus_start();
    (void)bus_send(write_address, &out->address_w);
    (void)bus_stop(&out->stop);
}

/* ---- leaving ------------------------------------------------------------------------------------------------------------------- */
/* a macro, like the pin ones, so that register and mask are constants at every use */
#define restore_bits(reg, mask, entry) apx_spr_write(reg, (apx_spr_read(reg) & ~(uint32_t)(mask)) | ((entry) & (uint32_t)(mask)))
/* Put back the entry value of every bit written above (index into entry[] = position in stk_regs). 0x90a0 (command) and 0x909c (data out)
 * are not written back: a command register cannot be "restored". */
void stk_restore(const uint32_t entry[STK_REGS]) {
    restore_bits(0x9094, 0x80u, entry[6]);            /* I2C enable as found */
    apx_spr_write(0x9090, entry[5]);                  /* I2C divider as found */
    restore_bits(0x884c, 0x1f00u, entry[4]);          /* MCLK divider, source, enable as found */
    restore_bits(0x8848, 0x20u, entry[3]);
    restore_bits(0x8850, 0x04000000u, entry[2]);
    restore_pins(0x800c, 0xa002u, entry[10]);         /* levels first, then direction and the rest */
    restore_pins(0x804c, 0xfffeu, entry[11]);
    restore_pins(0x808c, 0xa002u, entry[12]);
    restore_pins(0x80cc, 0xa002u, entry[13]);
    restore_pins(0x810c, 0xfffeu, entry[14]);
    restore_pins(0x814c, 0x0002u, entry[15]);
    restore_pins(0x81cc, 0x0002u, entry[16]);
    restore_pins(0x820c, 0x0002u, entry[17]);
    restore_pins(0x838c, 0xa002u, entry[18]);
    restore_bits(0x8348, 0xc07u, entry[1]);           /* MCLK and I2C mux as found */
    restore_bits(0x8868, 0x1fbfu, entry[0]);          /* selector 1 (bit 12, code 11:7) and selector 0 (bit 5, code 4:0) as found */
}
void stk_sensor0_power_down(void) { pd1_configure_output(); pd1_write(1); }   /* 0x020490b0, 0x020490c0 */
void stk_i2c_off(void) {                              /* 0x0202b648 */
    mux_i2c(0);                                       /* 0x0202b664: 0x02027f98(18, 0) */
    apx_spr_write(0x9094, apx_spr_read(0x9094) & ~0x80u);   /* 0x0202b668..74 */
}
