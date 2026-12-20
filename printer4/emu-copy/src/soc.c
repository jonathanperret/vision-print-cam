/* JT5295 peripherals, all in the SPR space. Register meanings come from the SDK sources
 * (Action_Digital_Kids_Camera_DOOM/firmware/sdk/src/) and the values tools/lcdprobe.py read from the real camera
 * while the BootROM loader was running (logs/lcdprobe-*.json, "before"). */
#include "emu.h"
#include <stdlib.h>

uint32_t SPRV[0x10000];
uint32_t cpu_hz;
uint64_t frames_dma, bytes_pio;
static uint64_t base_ps, base_cycles;
static uint32_t period_ps;
void (*audio_sink)(const int16_t *, unsigned, unsigned);

uint64_t now_ps(void) { return base_ps + (cycles - base_cycles) * period_ps; }
static void set_cpu_hz(uint32_t hz) {
    base_ps = now_ps(); base_cycles = cycles; cpu_hz = hz; period_ps = (uint32_t)(1000000000000ull / hz);
}

/* ---- power-management chip behind 0x88e0/0x88ec (sdk/src/power.c): address byte, then value byte; odd address = write to address-1 */
static uint8_t pm[256], pm_address, pm_out; static unsigned pm_phase;
int soc_backlight(void) { return (pm[0x54] & 0x40) != 0; }
static void pm_byte(unsigned value) {
    if (!(SPRV[0x88e0] & 0x100)) { if (log_once(10, PC)) emu_log("PM data byte written outside a transaction: ignored"); return; }
    if (pm_phase == 0) { pm_address = (uint8_t)value; pm_out = 0; }
    else if (pm_phase == 1) {
        if (pm_address & 1) {
            uint8_t reg = pm_address & 0xfe, old = pm[reg];
            pm[reg] = (uint8_t)value; pm_out = 0;
            if (reg == 0x54 && ((old ^ value) & 0x40)) emu_log("backlight %s (PM 0x54 = %02x)", value & 0x40 ? "ON" : "off", value & 255);
            else if (verbose) emu_log("PM write %02x = %02x", reg, value & 255);
            if (reg == 0x40 && value == 0x02) { emu_log("PM 0x40 = 02: main power domain released"); stop_reason = STOP_POWER_OFF; }
        } else pm_out = pm[pm_address];
    }
    ++pm_phase;
}

/* ---- key ladder and the other ADC channels (sdk/src/adc.c) */
static unsigned key_adc = 1023;
void soc_set_key_adc(unsigned value) { key_adc = value; }
static int adc1_value = -1;            /* printer1 copy: VPCEMU_ADC1=n, what channel 1 (the head thermistor on this camera) reads */
static int adc1_later = -1; static double adc1_from = 0;   /* printer4 copy: VPCEMU_ADC1_AT=T:n, channel 1 reads n from T seconds on */
static unsigned adc_convert(unsigned channel) {
    if (channel == 3) return key_adc;
    if (channel == 1 && adc1_later >= 0 && (double)now_ps() / 1e12 >= adc1_from) return (unsigned)adc1_later;
    if (channel == 1 && adc1_value >= 0) return (unsigned)adc1_value;
    if (channel == 9) return 500;      /* battery divider: invented value */
    if (channel == 11) return 246;     /* internal reference: the value research/battery-spi.md quotes */
    if (log_once(11, channel)) emu_log("ADC channel %u is not modelled: reads 0", channel);
    return 0;
}

/* ---- screen: PIO bytes through 0xa858, frames through the compositor (sdk/src/display_st7789.c) */
static uint32_t lcd_flags = 0x10; static int dma_busy; static uint64_t dma_done_ps;
static inline int rs_is_data(void) { return (SPRV[0x8010] >> 2) & 1; }   /* PE2 */
static void lcd_poll(void) {
    if (dma_busy && now_ps() >= dma_done_ps) { dma_busy = 0; lcd_flags |= 8; SPRV[0xc80c] |= 1; }
}
static inline unsigned clamp8(int v) { return v < 0 ? 0 : v > 255 ? 255 : (unsigned)v; }
static void lcd_frame(void) {
    if (!(SPRV[0xc800] & 1) || !(SPRV[0xc818] & 1)) {
        if (log_once(12, PC)) emu_log("LCD frame trigger without the compositor's main plane (c800=%x c818=%x): not modelled", SPRV[0xc800], SPRV[0xc818]);
        return;
    }
    unsigned w = (SPRV[0xc810] & 0xffff) + 1, h = (SPRV[0xc810] >> 16) + 1, pitch = SPRV[0xc82c] * 4, cpitch = SPRV[0xc834] * 4;
    const uint8_t *luma = mem_ptr(SPRV[0xc828], pitch * h, 0), *chroma = mem_ptr(SPRV[0xc830], cpitch * ((h + 1) / 2), 0);
    if (!luma || !chroma || pitch < w || w > 1024 || h > 1024) {
        if (log_once(13, PC)) emu_log("LCD frame with bad planes (Y %08x VU %08x pitch %u, %ux%u): ignored", SPRV[0xc828], SPRV[0xc830], pitch, w, h);
        return;
    }
    if (SPRV[0xc818] != 0x52081 && log_once(14, SPRV[0xc818])) emu_log("compositor mode c818=%x is not the SDK's 0x52081: treated the same (NV21 to RGB565, 1:1)", SPRV[0xc818]);
    if (SPRV[0xa85c] != 0x02100008 && log_once(15, SPRV[0xa85c])) emu_log("LCD packing word a85c=%08x is not the SDK's 02100008: treated the same", SPRV[0xa85c]);
    uint32_t bytes = SPRV[0xa854] + 1, sent = 0; int data = rs_is_data();
    for (unsigned y = 0; y < h && sent + 2 <= bytes; ++y) {
        const uint8_t *yr = luma + y * pitch, *cr = chroma + (y / 2) * cpitch;
        for (unsigned x = 0; x < w && sent + 2 <= bytes; ++x, sent += 2) {
            int Y = yr[x], V = cr[x & ~1u] - 128, U = cr[x | 1u] - 128;            /* full-range BT.601, V first */
            unsigned r = clamp8(Y + ((359 * V) >> 8)), g = clamp8(Y - ((88 * U + 183 * V) >> 8)), b = clamp8(Y + ((454 * U) >> 8));
            unsigned pixel = (r >> 3) << 11 | (g >> 2) << 5 | (b >> 3);
            panel_byte(pixel >> 8, data); panel_byte(pixel & 255, data);
        }
    }
    ++frames_dma;
    /* Duration: one byte per 1.6 LCD clocks, fitted to the one figure in research/display-dma.md (220x176 in about 17 ms at divider 20). Unverified. */
    unsigned divider = (SPRV[0x887c] >> 2) + 1;
    dma_busy = 1; dma_done_ps = now_ps() + (uint64_t)sent * divider * 8 / 5 * period_ps;
}

/* ---- SPI NOR flash on 0x9000/0x9244.. (sdk/src/spi.c). Writes change the in-memory copy only. */
static uint8_t *flash; static uint32_t flash_size = 0x200000, flash_address, spi_flags;
static unsigned flash_command, flash_count; static int flash_wel;
static const uint8_t jedec[3] = { 0x5e, 0x40, 0x15 };
int soc_flash_load(const char *path) {
    FILE *f = fopen(path, "rb"); if (!f) return -1;
    size_t n = fread(flash, 1, flash_size, f); fclose(f);
    return n == flash_size ? 0 : -1;
}
static unsigned flash_byte(unsigned out) {
    unsigned in = 0xff, n = flash_count++;
    if (n == 0) { flash_command = out; flash_address = 0;
        if (out != 0x9f && out != 0x05 && out != 0x06 && out != 0x03 && out != 0x02 && out != 0x20 && log_once(16, out)) emu_log("SPI flash command %02x is not modelled", out);
        if (out == 0x06) flash_wel = 1;
        return in; }
    switch (flash_command) {
    case 0x9f: in = jedec[(n - 1) % 3]; break;
    case 0x05: in = flash_wel ? 2 : 0; break;
    case 0x03: if (n <= 3) flash_address = flash_address << 8 | out; else in = flash[(flash_address++) % flash_size]; break;
    case 0x02: if (n <= 3) flash_address = flash_address << 8 | out; else if (flash_wel) flash[(flash_address++) % flash_size] &= (uint8_t)out; break;
    case 0x20: if (n <= 3) flash_address = flash_address << 8 | out;
        if (n == 3 && flash_wel) { memset(flash + (flash_address % flash_size & ~0xfffu), 0xff, 0x1000); emu_log("SPI flash sector %06x erased (in the emulator's memory copy only)", flash_address & ~0xfffu); }
        break;
    }
    return in;
}
static void spi_start(uint32_t value) {
    spi_flags &= ~((value >> 16) & 0x3ff);
    int selected = !(SPRV[0x9000] & 0x4000);
    if (value & 1) {
        unsigned in = selected ? flash_byte(SPRV[0x9250] & 255) : 0xff;
        if (SPRV[0x9000] & 0x80) SPRV[0x9250] = in;
        spi_flags |= 1;
    }
    if (value & 2) {
        uint32_t length = (SPRV[0x9254] + 1) * 4; uint8_t *p = mem_ptr(SPRV[0x9258], length, 1);
        if (!p) { if (log_once(17, PC)) emu_log("SPI DMA to %08x + %u outside memory: ignored", SPRV[0x9258], length); }
        else if (SPRV[0x900c] & 0x80) for (uint32_t i = 0; i < length; ++i) p[i] = (uint8_t)(selected ? flash_byte(0xff) : 0xff);
        else for (uint32_t i = 0; i < length; ++i) if (selected) flash_byte(p[i]);
        spi_flags |= 2;
    }
}

/* ---- audio DAC 0x9140.. (sdk/src/audio.c): 16-bit mono blocks by DMA, with a one-deep queue; codec registers through 0x915c/0x9160 */
static struct { uint32_t address, halfwords; } aq[4]; static unsigned aq_count;
static uint32_t a_position, a_remaining, a_status, codec[64], a_rate = 16000;
static int a_playing; static uint64_t a_time_ps;
static FILE *wav; static uint32_t wav_samples, wav_rate;
static void wav_header(void) {
    uint32_t bytes = wav_samples * 2, h[11] = { 0x46464952, 36 + bytes, 0x45564157, 0x20746d66, 16, 0x00010001, wav_rate, wav_rate * 2, 0x00100002, 0x61746164, bytes };
    fseek(wav, 0, SEEK_SET); fwrite(h, 4, 11, wav); fseek(wav, 0, SEEK_END);
}
int soc_wav_open(const char *path) { wav = fopen(path, "wb"); if (!wav) return -1; wav_rate = 16000; wav_header(); return 0; }
void soc_wav_close(void) { if (wav) { wav_header(); fclose(wav); wav = NULL; } }
static void audio_emit(const int16_t *samples, unsigned n, unsigned rate) {
    if (wav) { if (!wav_samples) wav_rate = rate; fwrite(samples, 2, n, wav); wav_samples += n; }
    if (audio_sink && samples) audio_sink(samples, n, rate);
}
static void audio_run(void) {
    uint64_t now = now_ps(), step = 1000000000000ull / a_rate;
    int16_t buffer[256]; unsigned n = 0;
    while (now - a_time_ps >= step) {
        a_time_ps += step;
        int16_t sample = 0;
        if (a_playing) {
            if (!aq_count) { a_playing = 0; a_status |= 4; a_remaining = 0; }
            else {
                const uint8_t *p = mem_ptr(aq[0].address + 2 * a_position, 2, 0);
                if (p) memcpy(&sample, p, 2);
                if (a_remaining) --a_remaining;
                if (++a_position >= aq[0].halfwords) { a_position = 0; --aq_count; memmove(aq, aq + 1, sizeof aq[0] * aq_count); if (!aq_count) { a_playing = 0; a_status |= 4; a_remaining = 0; } }
            }
        }
        buffer[n++] = sample;
        if (n == 256) { audio_emit(buffer, n, a_rate); n = 0; }
    }
    if (n) audio_emit(buffer, n, a_rate);
}
void soc_service(void) { audio_run(); }
static unsigned codec_rate(void) {
    unsigned selector = (codec[0] >> 4) & 15;      /* board.h APX_AUDIO_SELECTOR_*: 144 MHz 10/6/2, 96 MHz 8/4/0 */
    unsigned base = cpu_hz > 120000000u ? 2 : 0;
    if (selector == base + 8) return 8000;
    if (selector == base + 4) return 16000;
    if (selector == base) return 32000;
    if (log_once(18, selector)) emu_log("audio rate selector %u unknown: 16000 Hz assumed", selector);
    return 16000;
}

/* ---- register table */
static int known_storage(uint32_t s) {
    return s == 0x11 || s == 0x18 || s == 0x20 || s == 0x30 || s == 0x40 ||       /* CPU status and exception registers */
           (s >= 0x1800 && s <= 0x181c) || (s >= 0x2000 && s <= 0x2008) ||          /* cache control and maintenance */
           s == 0x4800 ||                                                           /* interrupt mask */
           (s >= 0x8000 && s <= 0x83fc) ||                                          /* GPIO latches, direction, pulls, pin mux */
           (s >= 0x8840 && s <= 0x887c) ||                                          /* clock gates, dividers, analog control */
           (s >= 0x9000 && s <= 0x900c) || (s >= 0x9244 && s <= 0x927c) ||          /* SPI */
           (s >= 0x9080 && s <= 0x908c) || (s >= 0x9140 && s <= 0x9160) || (s >= 0x9170 && s <= 0x9178) ||
           (s >= 0x9800 && s <= 0x9808) || (s >= 0x9830 && s <= 0x9838) || (s >= 0x9840 && s <= 0x9870) ||          /* timer; USB vendor registers */
           (s >= 0xa000 && s <= 0xa0fc) ||                                          /* USB core */
           (s >= 0xa800 && s <= 0xa86c) || (s >= 0xc800 && s <= 0xc92c) ||          /* LCD and compositor */
           (s >= 0xd800 && s <= 0xd840) || s == 0x880c || s == 0x88e0 || s == 0x88ec;
}
static uint64_t uart_last_ps; static char uart_line[256]; static unsigned uart_n;
static void uart_put(unsigned c) {
    if (c == '\r') return;
    if (c == '\n' || uart_n == sizeof uart_line - 1) { uart_line[uart_n] = 0; fprintf(stderr, "[uart %9.4fs] %s\n", (double)now_ps() / 1e12, uart_line); uart_n = 0; if (c == '\n') return; }
    uart_line[uart_n++] = (char)c;
}
static void sensorid_hooks_init(void);   /* sensorid copy */
static uint32_t paper_level(uint32_t v);   /* printer3 copy */
void soc_init(void) {
    memset(SPRV, 0, sizeof SPRV);
    base_ps = 0; base_cycles = cycles; set_cpu_hz(96000000);
    /* The state the BootROM loader hands over, read from the real camera (logs/lcdprobe-20261220-165202.json, "before"). */
    static const uint32_t seen[][2] = { {0x4800,0x00808000},{0x8840,0x00008000},{0x8348,0x00000b43},{0x887c,0x00000028},{0x886c,0x115a3c1f},
        {0x8874,0x00000200},{0x8388,0x0000ffff},{0x8048,0x0000e01f},{0x8108,0x0000ffff},{0x8390,0x00000fff},{0x8050,0x000003e9},
        {0x8110,0x000003ff},{0x8010,0x00000016},{0x88e0,0x00220241},{0xa800,0x00000031},{0xa804,0x00980000},{0xa808,6},{0xa80c,0x44},
        {0xa810,0x090000ff},{0xa840,0xf0},{0xa844,0x140},{0xa848,0xef},{0xa84c,0x13f},{0xa854,0x000257ff},{0xa85c,0x82100008},
        {0xc800,1},{0xc818,0x00052081},{0x880c,0x1d} };
    for (unsigned i = 0; i < sizeof seen / sizeof seen[0]; ++i) SPRV[seen[i][0]] = seen[i][1];
    /* What sdk/src/clock.c requires of a USB launch ("loader-96"): the 96 MHz PLL pair and the timer set-up. */
    SPRV[0x8858] = 0x1623; SPRV[0x885c] = 0x0b71b000; SPRV[0x9800] = 0x721; SPRV[0x9808] = 0x3fff;
    memset(pm, 0, sizeof pm);
    pm[0x40] = 0x16; pm[0x42] = 0x50; pm[0x44] = 0x00; pm[0x54] = 0x21; pm[0x58] = 0x0c; pm[0x5a] = 0x08;   /* same log */
    pm_phase = 0; lcd_flags = 0x10; dma_busy = 0;
    sensorid_hooks_init();
    if (!flash) { flash = malloc(flash_size); memset(flash, 0xff, flash_size); }
    aq_count = 0; a_playing = 0; a_remaining = a_status = 0; a_time_ps = 0;
}

/* printer1 copy: timer 3 as the stock set-up 0x020290b0 implies: control = prescaler << 11 | 9, the counter runs at the CPU clock >> prescaler
 * and wraps after the reload value 0x9838. Only the free-running use is modelled (no interrupt). The real rate is what the image measures. */
static uint64_t timer3_base_cycles; static uint32_t timer3_base_count;
static uint32_t timer3_count(void) {
    uint32_t control = SPRV[0x9830], period = (SPRV[0x9838] & 0xffff) + 1;
    if (!(control & 1)) return timer3_base_count;
    return (uint32_t)((timer3_base_count + ((cycles - timer3_base_cycles) >> ((control >> 11) & 7))) % period);
}
uint32_t spr_read(uint32_t s) {
    s &= 0xffff;
    switch (s) {
    case 0x9804: return (uint32_t)(now_ps() / TICK_PS) & 0x3fff;
    case 0x9834: return timer3_count();                      /* printer1 copy */
    case 0xa804: lcd_poll(); return (dma_busy ? 0 : 0x80000000u) | (SPRV[s] & 0x00ff0000u) | lcd_flags;
    case 0xc80c: lcd_poll(); return SPRV[s];
    case 0x88e0: return SPRV[s] & ~8u;                       /* PM transfer never busy */
    case 0x88ec: return pm_out;
    case 0x908c: return 2;                                   /* UART: transmitter idle, nothing received */
    case 0x9088: return 0;
    case 0x9084: return 0;                                   /* write-only divider reads zero (board.h) */
    case 0x9170: return SPRV[s] & ~0xc0u;                    /* ADC: conversion finished */
    case 0x9178: return SPRV[s];
    case 0x9248: return spi_flags;
    case 0x9150: audio_run(); return a_status;
    case 0x9158: audio_run(); return a_playing ? a_remaining : (a_status & 4 ? 7 : 0);
    case 0x915c: return SPRV[s] & 0x7fffffffu;               /* codec transaction never busy */
    case 0xd804: return SPRV[s] | 8;                         /* USB PHY ready */
    case 0x880c: return SPRV[s];
    case 0x8000: return paper_level(SPRV[s]);                /* printer3 copy */
    }
    if (s >= 0xa000 && s <= 0xa0fc) {                        /* USB core with no host: no interrupts, no bus reset, empty endpoints */
        unsigned offset = (s - 0xa000) / 4;
        return (offset == 0 || offset == 1 || offset == 6 || offset == 7 || offset == 8 || offset == 9 || offset == 0xb || offset == 0xe) ? SPRV[s] : 0;
    }
    if (!known_storage(s)) { if (log_once(1, s)) emu_log("read of unmodelled SPR %04x: returns the last value written, %08x", s, SPRV[s]); }
    else if (verbose > 1 && log_once(6, s)) emu_log("read of storage-only SPR %04x = %08x", s, SPRV[s]);
    return SPRV[s];
}

/* ---- sensorid copy: additions (see ../NOTES.md). Nothing below exists in emu/src/soc.c. ------------------------------------------
 * (printer1 copy adds: VPCEMU_ADC1=n for ADC channel 1, and timer 3 at 0x9830..0x9838.)
 * VPCEMU_WTRACE=file   every SPR write, one line: time, PC, register, stored value before, value written
 * VPCEMU_SPR=a=b,...   initial register values (hex) on top of soc_init's
 * VPCEMU_I2C=w:r:v     an invented I2C device at write address w that returns v for register r (anything else: 00); other addresses do not
 *                      acknowledge. Without it the controller is plain storage and never reports "done", as in emu/. The controller
 *                      behaviour is a guess that fits the stock transfer code (0x0202b68c..0x0202b7d4); it only exercises the image's ACK path. */
static FILE *wtrace; static int wtrace_tried;
/* printer3 copy: VPCEMU_PAPER=present | none | out:N   a paper sensor on PA7 powered by PB6, as step 2 measured it on the camera
 * (logs/printer2-*.log): with PA7 an input (0x8040 bit 7), a read of 0x8000 gives bit 7 = 0 if PB6 is high (0x8004 bit 6) and there is
 * paper, else 1. out:T: paper until T seconds of emulated time, none after (the paper runs out). Without the variable 0x8000 is plain
 * storage. */
static int paper_model = -1; static double paper_until = 0;
static uint32_t paper_level(uint32_t v) {
    if (paper_model < 0 || !(SPRV[0x8040] & 0x80)) return v;
    int paper = 0;
    if (SPRV[0x8004] & 0x40) {
        if (paper_model == 1) paper = 1;
        else if (paper_model == 2 && (double)now_ps() / 1e12 < paper_until) paper = 1;
    }
    return paper ? v & ~0x80u : v | 0x80u;
}
/* ---- printer4 copy: VPCEMU_HEAD=file, an INVENTED model of the thermal head, to see what the image sends it. Nothing here was read from a
 * datasheet or measured: no datasheet of this head is known. It is the usual 384-dot head interface, as the stock driver (0x0204ab68) drives
 * it: a 384-stage shift register clocked by PD13 (0x800c bit 13), data PD15 (bit 15) taken at each rising clock edge, the new bit entering
 * stage 0 and every other bit moving one stage on; a latch copying the shift register to the dot drivers while PB5 (0x8004 bit 5) is low;
 * the latched dots heated while PA9 (0x8000 bit 9) is high, if PB6 (0x8004 bit 6) is high. After 384 clocks the first bit shifted is in
 * stage 383, the last in stage 0, so "stage n" = the stock buffer's row n; which physical side stage 0 is on is unknown.
 * The file gets one line per event (times in emulated seconds):
 *   P t level n          PB6 changed; n = clock edges seen while PB6 was low (counted apart: the shift count restarts when PB6 rises)
 *   M t state            the motor phases changed (bit 0 PD0, 1 PE10, 2 PA3, 3 PE11)
 *   L t clocks pa9 pb6   latch (PB5 falling edge): clocks since the previous latch, PA9 and PB6 levels then
 *   S t us pb6 clocks hex  strobe pulse (PA9 high then low): rise time, length in us, PB6 at the rise, clock edges during the pulse, the 384
 *                        latched dots at the rise as 96 hex digits, stage 383 first
 *   X t text             something a real head would not like (clock or latch while PA9 is high, PA9 high while PB6 is low, PA9 still
 *                        high at the end) */
static FILE *head_log;
static uint8_t head_sr[384], head_latched[384];
static unsigned head_clocks, head_pulse_clocks;
static double head_rise = -1; static int head_rise_pb6;
static char head_rise_hex[97];
static unsigned head_phases(void) {
    return (SPRV[0x800c] & 1 ? 1u : 0u) | (SPRV[0x8010] & 0x400 ? 2u : 0u) | (SPRV[0x8000] & 8 ? 4u : 0u) | (SPRV[0x8010] & 0x800 ? 8u : 0u);
}
static void head_hex(char *out, const uint8_t *dots) {
    for (int n = 0; n < 96; ++n) {
        unsigned nib = 0;
        for (int b = 0; b < 4; ++b) nib = nib << 1 | dots[383 - (4 * n + b)];
        out[n] = "0123456789abcdef"[nib];
    }
    out[96] = 0;
}
static void head_write(uint32_t s, uint32_t old, uint32_t v) {
    if (!head_log || (s != 0x8000 && s != 0x8004 && s != 0x800c && s != 0x8010)) return;
    const double t = (double)now_ps() / 1e12;
    const unsigned phases_before = head_phases();
    const int pa9 = (SPRV[0x8000] >> 9) & 1, pb6 = (SPRV[0x8004] >> 6) & 1;
    SPRV[s] = v;                                         /* the caller stores it again: these are plain storage */
    if (s == 0x800c && (v & 0x2000) && !(old & 0x2000)) {       /* PD13 rising edge: shift PD15 in */
        memmove(head_sr + 1, head_sr, 383); head_sr[0] = (v >> 15) & 1; ++head_clocks;
        if (pa9) { ++head_pulse_clocks; fprintf(head_log, "X %.6f clock edge while PA9 is high\n", t); }
    }
    if (s == 0x8004 && (old & 0x20) && !(v & 0x20)) {          /* PB5 falling edge: latch */
        memcpy(head_latched, head_sr, 384);
        fprintf(head_log, "L %.6f %u %d %d\n", t, head_clocks, pa9, pb6); head_clocks = 0;
        if (pa9) fprintf(head_log, "X %.6f latch while PA9 is high\n", t);
    }
    if (s == 0x8004 && !(v & 0x20) && (v ^ old) & ~0x20u) memcpy(head_latched, head_sr, 384);   /* transparent while low */
    if (s == 0x8004 && (v ^ old) & 0x40) {
        fprintf(head_log, "P %.6f %u %u\n", t, (v >> 6) & 1, (v & 0x40) ? head_clocks : 0u);
        if (v & 0x40) head_clocks = 0;
        if (!(v & 0x40) && pa9) fprintf(head_log, "X %.6f PB6 fell while PA9 is high\n", t);
    }
    if (s == 0x8000 && (v & 0x200) && !(old & 0x200)) {         /* PA9 rises */
        head_rise = t; head_rise_pb6 = pb6; head_pulse_clocks = 0; head_hex(head_rise_hex, head_latched);
        if (!pb6) fprintf(head_log, "X %.6f PA9 rose while PB6 is low\n", t);
    }
    if (s == 0x8000 && !(v & 0x200) && (old & 0x200) && head_rise >= 0) {   /* PA9 falls */
        fprintf(head_log, "S %.6f %.3f %d %u %s\n", head_rise, (t - head_rise) * 1e6, head_rise_pb6, head_pulse_clocks, head_rise_hex);
        head_rise = -1;
    }
    const unsigned phases = head_phases();
    if (phases != phases_before) fprintf(head_log, "M %.6f %u\n", t, phases);
    SPRV[s] = old;                                       /* spr_write stores v itself */
}
void soc_head_finish(void) {
    if (!head_log) return;
    if ((SPRV[0x8000] >> 9) & 1) fprintf(head_log, "X %.6f PA9 high at the end of the run\n", (double)now_ps() / 1e12);
    fclose(head_log); head_log = NULL;
}

static int i2c_model = -1; static unsigned i2c_dev, i2c_idreg, i2c_idval, i2c_selected, i2c_reading, i2c_pointer, i2c_first;
static void i2c_command(uint32_t v) {
    uint32_t status = SPRV[0x90a4];
    if (v & 1) status &= ~1u;                                        /* acknowledge "done" */
    if (v == 0x80) { i2c_first = 1; i2c_selected = 0; }              /* START */
    else if (v == 0x40) { i2c_selected = 0; status |= 1; status &= ~0x80u; }   /* STOP */
    else if (v & 0x10) {                                             /* send the byte in 0x909c */
        unsigned byte = SPRV[0x909c] & 255, ack = 0;
        if (i2c_first) { i2c_first = 0; i2c_selected = (byte & 0xfe) == i2c_dev; i2c_reading = byte & 1; ack = i2c_selected; }
        else if (i2c_selected && !i2c_reading) { i2c_pointer = byte; ack = 1; }
        status = (status & ~0x80u) | (ack ? 0 : 0x80u) | 1;
    } else if (v & 0x20) {                                           /* receive one byte */
        SPRV[0x9098] = i2c_selected && i2c_reading ? (i2c_pointer == i2c_idreg ? i2c_idval : 0) : 0xff;
        status = (status & ~0x80u) | 1 | ((v & 8) ? 0x80u : 0);      /* bit 3: the master does not acknowledge (guess) */
    }
    SPRV[0x90a4] = status; SPRV[0x90a0] = 0;                         /* command bits read back as zero (guess) */
}
static void sensorid_hooks_init(void) {
    const char *e = getenv("VPCEMU_SPR");
    while (e && *e) { unsigned a, b; int n = 0; if (sscanf(e, "%x=%x%n", &a, &b, &n) != 2) break; SPRV[a & 0xffff] = b; e += n; if (*e == ',') ++e; }
    e = getenv("VPCEMU_ADC1"); if (e) adc1_value = atoi(e);
    e = getenv("VPCEMU_PAPER");                              /* printer3 copy */
    if (e) { if (!strcmp(e, "present")) paper_model = 1; else if (!strcmp(e, "none")) paper_model = 0;
             else if (!strncmp(e, "out:", 4)) { paper_model = 2; paper_until = atof(e + 4); } }
    e = getenv("VPCEMU_ADC1_AT");                            /* printer4 copy */
    if (e && sscanf(e, "%lf:%d", &adc1_from, &adc1_later) != 2) adc1_later = -1;
    e = getenv("VPCEMU_HEAD");                               /* printer4 copy */
    if (e) head_log = fopen(e, "w");
    e = getenv("VPCEMU_I2C");
    i2c_model = e && sscanf(e, "%x:%x:%x", &i2c_dev, &i2c_idreg, &i2c_idval) == 3;
}

void spr_write(uint32_t s, uint32_t v) {
    s &= 0xffff;
    uint32_t old = SPRV[s];
    if (!wtrace_tried) { wtrace_tried = 1; const char *path = getenv("VPCEMU_WTRACE"); if (path) wtrace = fopen(path, "w"); }
    if (wtrace) fprintf(wtrace, "%.6f %08x %04x %08x %08x\n", (double)now_ps() / 1e12, PC, s, old, v);
    head_write(s, old, v);                                   /* printer4 copy */
    if (s == 0x90a0 && i2c_model > 0) { i2c_command(v); return; }
    switch (s) {
    case 0x8858: SPRV[s] = v;                                /* PLL1 control, written after the coefficient (clock_pair.S) */
        { uint32_t hz = SPRV[0x885c] / 2;                    /* 0x112a8800 = 288000000 for 144 MHz, 0x0b71b000 = 192000000 for 96 MHz */
          if (hz >= 1000000 && hz <= 400000000) { if (hz != cpu_hz) { emu_log("PLL1: CPU clock %u Hz", hz); set_cpu_hz(hz); } }
          else emu_log("PLL1 coefficient %08x not understood: clock unchanged", SPRV[0x885c]); }
        return;
    case 0x880c:                                             /* watchdog (sdk/src/watchdog.c) */
        if (v == 0x39) { emu_log("watchdog control = 0x39: immediate reset"); stop_reason = STOP_WDT_RESET; }
        else if (v == 0x5500) SPRV[s] = 0;
        else if ((v & 0x70000) == 0x50000) SPRV[s] = 0x18 | (v & 7);
        else if (log_once(19, v)) emu_log("watchdog control write %08x not understood", v);
        return;
    case 0x88e0: if ((v & 0x100) && !(old & 0x100)) pm_phase = 0; SPRV[s] = v; return;
    case 0x88ec: pm_byte(v & 255); return;
    case 0x8874: SPRV[s] = v;                                /* bit 8 set = panel reset line low (display_st7789.c panel_reset) */
        if ((v & 0x100) && !(old & 0x100)) panel_hw_reset();
        return;
    case 0x9088: uart_put(v & 255); uart_last_ps = now_ps(); return;
    case 0x9830: case 0x9838: timer3_base_count = timer3_count(); timer3_base_cycles = cycles; SPRV[s] = v; return;   /* printer1 copy */
    case 0x9834: SPRV[s] = v; timer3_base_count = v & 0xffff; timer3_base_cycles = cycles; return;
    case 0x9170: SPRV[s] = v;
        if (v & 0x80) SPRV[0x9178] = adc_convert(v & 15);
        return;
    case 0x9244: SPRV[s] = v; spi_start(v); return;
    case 0x9248: spi_flags = v; return;
    case 0x9000: SPRV[s] = v; if ((v & 0x4000) && !(old & 0x4000)) flash_count = 0; if (!(v & 0x4000) && (old & 0x4000)) flash_count = 0; return;
    case 0x914c: audio_run(); SPRV[s] = v;
        if (v == 7) { a_playing = 0; aq_count = 0; a_remaining = 0; a_status = 0; a_position = 0; }
        else if (v == 8) { a_rate = codec_rate(); a_playing = aq_count != 0; a_status = 0; }
        else if (log_once(20, v)) emu_log("DAC command %x not understood", v);
        return;
    case 0x9158: audio_run();
        if (v) { if (aq_count < 4) { aq[aq_count].address = SPRV[0x9148]; aq[aq_count].halfwords = v; ++aq_count; a_remaining += v; }
                 else if (log_once(21, PC)) emu_log("DAC queue overflow"); }
        return;
    case 0x915c: SPRV[s] = v;
        { unsigned index = (v >> 24) & 63; if (v & 0x40000000u) codec[index] = v & 0xffffffu; else SPRV[0x9160] = codec[index]; }
        return;
    case 0xa800: SPRV[s] = v;
        if (!(v & 1)) dma_busy = 0;
        if ((v & 2) && !(old & 2)) lcd_frame();
        return;
    case 0xa804: SPRV[s] = v & 0x00ff0000u; lcd_flags &= ~((v >> 8) & 0x1f); return;
    case 0xa858: panel_byte(v & 255, rs_is_data()); ++bytes_pio; return;
    case 0x181c: case 0x180c: case 0x1814: SPRV[s] = v; return;   /* cache maintenance: nothing to do */
    }
    SPRV[s] = v;
    if (!known_storage(s)) { if (log_once(2, s)) emu_log("write to unmodelled SPR %04x = %08x: stored only", s, v); }
    else if (verbose > 1 && log_once(7, s)) emu_log("write to storage-only SPR %04x = %08x", s, v);
}
