/* Boot hook for the Vision Print Camera 211646 (see ../README.md, step 2 B). The BootROM loads this from flash 0x1fa000 (sectors
 * the stock firmware never writes: its photo album, which has room for no photo on this flash), and the vendor bootstrap calls it
 * instead of the stock application.
 *
 *   - a card holding 0:/APPS/BOOT.APX, valid, for this board, with a cold-boot entry (pack_app.py --spi-entry):
 *     staged below 0x02080000, every window cleared, its segments copied by a trampoline, entered at its apx_spi_entry;
 *   - anything else (no card, no file, a file refused for any reason): the stock application loaded from flash exactly as the
 *     BootROM loads it (stock.h, checked against the dump by pack_hook.py) and entered at its entry.
 * In both cases the registers the bootstrap gave are restored first (start.S), and the SD controller and its pins are put back as
 * found. Interrupts stay as the bootstrap left them (off: its handlers call into the stock application). */
#include <stdint.h>
#include <string.h>
#include <appotech/sd.h>
#include "ff.h"
#include "diskio.h"
#include "stock.h"

#define STAGE 0x02000000u           /* staging for a whole .apx, as apx_app_launch's */
#define JOBS 0x0207e000u
#define TRAMPOLINE 0x0207f000u
#define CLAIM_START 0x02080000u
#define CLAIM_END 0x02400000u
#define APX_MAGIC 0x41585041u
#define MAX_WINDOWS 8u
#define MAX_SEGMENTS 16u
#define BOOT_FILE "0:/APPS/BOOT.APX"
#define BOARD "vision-211646"

static inline uint32_t rd(uint32_t r) { uint32_t v; __asm__ volatile("l.mfspr %0,%1,0" : "=&r"(v) : "r"(r) : "memory"); return v; }
static inline void wr(uint32_t r, uint32_t v) { __asm__ volatile("l.mtspr %0,%1,0" ::"r"(r), "r"(v) : "memory"); }

/* ---- what the SD path may change, put back before leaving (sd.c sd_init_once and its controller registers) */
static const uint16_t sd_regs[] = {0x8840, 0x9280, 0x8344, 0x8100, 0x8080, 0x80c0, 0x8000, 0x8040, 0x9880, 0x9888, 0x988c, 0x9890, 0x9894};
static uint32_t sd_saved[sizeof(sd_regs) / sizeof(sd_regs[0])];
static void sd_regs_save(void) { for (unsigned i = 0; i < sizeof(sd_regs) / sizeof(sd_regs[0]); ++i) sd_saved[i] = rd(sd_regs[i]); }
static void sd_regs_restore(void) {
    /* the controller first (sd.c's own shutdown: transfer and command modes off, events acknowledged), then its clock and pins */
    apx_sd_shutdown();
    for (int i = sizeof(sd_regs) / sizeof(sd_regs[0]) - 1; i >= 0; --i) wr(sd_regs[i], sd_saved[i]);
}

/* ---- the services sd.c and FatFs expect from the SDK runtime, reduced to what a boot hook may do */
static void feed(void) { if (rd(0x880c)) wr(0x880c, 0x5001d); }  /* the BootROM's watchdog, as the SDK flasher feeds it */
void apx_maintenance(void) { feed(); }
void apx_usb_poll(void) {}
void apx_buttons_poll(void) {}
void ff_appotech_progress(void) { feed(); }
/* 32768 Hz from the 14-bit counter at 0x9804, as the SDK's apx_ticks; and one tick more every 64 calls whatever the counter does,
 * so every wait in sd.c ends even if that timer is not running yet this early after a cold boot. */
static uint32_t ticks_acc, ticks_prev, ticks_calls;
uint32_t apx_ticks(void) {
    uint32_t now = rd(0x9804) & 0x3fff;
    ticks_acc += (now - ticks_prev) & 0x3fff; ticks_prev = now;
    if (!(++ticks_calls & 63)) ++ticks_acc;
    return ticks_acc;
}
/* Caches are off from the bootstrap (research/spi-boot-recovery.md); keep the SDK's maintenance anyway, it is harmless. */
int apx_dma_clean(const void *buffer, size_t length) {
    uintptr_t a = (uintptr_t)buffer;
    while (length) { size_t n = length > 4096 ? 4096 : length; unsigned lines = (a + n - (a & ~(uintptr_t)15) - 1) >> 4;
        __asm__ volatile("l.mtspr r0,%0,0x181c\n\tl.mtspr r0,%1,0x180c" ::"r"(lines), "r"(a) : "memory"); a += n; length -= n; }
    return 0;
}
int apx_dma_invalidate(void *buffer, size_t length) {
    uintptr_t a = (uintptr_t)buffer;
    while (length) { size_t n = length > 4096 ? 4096 : length; unsigned lines = (a + n - (a & ~(uintptr_t)15) - 1) >> 4;
        __asm__ volatile("l.mtspr r0,%0,0x181c\n\tl.mtspr r0,%1,0x1814" ::"r"(lines), "r"(a) : "memory"); a += n; length -= n; }
    return 0;
}

/* ---- FatFs disk, read only */
DSTATUS disk_status(BYTE d) { return d || !apx_sd_get_info()->initialized ? STA_NOINIT : 0; }
DSTATUS disk_initialize(BYTE d) { if (d) return STA_NOINIT; if (!apx_sd_get_info()->initialized) apx_sd_init(); return disk_status(d); }
DRESULT disk_read(BYTE d, BYTE *buffer, LBA_t sector, UINT count) {
    if (d || !buffer || !count) return RES_PARERR;
    return apx_sd_read(sector, buffer, count) == APX_SD_OK ? RES_OK : RES_ERROR;
}
DRESULT disk_ioctl(BYTE d, BYTE command, void *buffer) {
    if (d) return RES_PARERR;
    if (command == GET_SECTOR_SIZE) { *(WORD *)buffer = 512; return RES_OK; }
    return command == CTRL_SYNC ? RES_OK : RES_PARERR;
}

/* ---- the flash, read the way the SDK's SRAM flasher reads it in the state the BootROM leaves (boot/flasher.c) */
static void upd(uint32_t r, uint32_t mask, uint32_t value) { wr(r, (rd(r) & ~mask) | (value & mask)); }
static void cs(unsigned high) { upd(0x9000, 0x4000, high ? 0x4000 : 0); }
static int spi_byte(unsigned v, unsigned receive, uint8_t *out) {
    upd(0x9000, 0x80, receive ? 0x80 : 0); wr(0x9250, v); wr(0x9244, 1);
    for (unsigned n = 0; n < 200000; ++n) { if (rd(0x9248) & 1) { if (out) *out = rd(0x9250); return 0; } if (!(n & 1023)) feed(); }
    return -1;
}
/* 512 bytes by DMA exactly as the BootROM's own block read does it (BootROM 0x104ca0: 0x9000 bit 1, 0x900c |= 0x85, 128 words to
 * 0x9258, 0x9244 |= 0x20000 then |= 2, wait for 0x9248 bit 1, then both bits cleared again). Caches are off, so no maintenance. */
static int dma512(uint32_t to) {
    upd(0x9000, 2, 2); upd(0x900c, 0x85, 0x85);
    wr(0x9254, 127); wr(0x9258, to);
    wr(0x9244, rd(0x9244) | 0x20000); wr(0x9244, rd(0x9244) | 2);
    unsigned n = 0;
    while (!(rd(0x9248) & 2)) if (++n > 2000000) return -1;
    upd(0x9000, 2, 0); wr(0x900c, rd(0x900c) & 0xfff3ff00u);
    return 0;
}
/* length a multiple of 512 and `to` word aligned (the stock application: 0x3e2 blocks to 0x02000000) */
static int flash_read(uint32_t address, uint8_t *to, uint32_t length) {
    int e = 0;
    for (uint32_t done = 0; !e && done < length; done += 512) {
        cs(1); cs(0);
        e = spi_byte(0x03, 0, 0);
        for (int shift = 16; !e && shift >= 0; shift -= 8) e = spi_byte(((address + done) >> shift) & 255, 0, 0);
        if (!e) e = dma512((uint32_t)(uintptr_t)(to + done));
        cs(1);
        feed();
    }
    return e;
}

/* ---- .apx (appotech-sdk tools/pack_app.py; reserved[0] = the image's apx_spi_entry, added by --spi-entry) */
struct apx_header { uint32_t magic, version, header_bytes, entry, window_count, segment_count; char board[32], build_id[24];
                    uint32_t clock_policy, header_crc, spi_entry, reserved; };
_Static_assert(sizeof(struct apx_header) == 96, ".apx header");
struct apx_window { uint32_t base, length; };
struct apx_segment { uint32_t address, bytes, memory_bytes, crc, offset; };

static uint32_t crc32(uint32_t crc, const uint8_t *p, size_t n) {
    static const uint32_t nib[16] = {0x00000000, 0x1db71064, 0x3b6e20c8, 0x26d930ac, 0x76dc4190, 0x6b6b51f4, 0x4db26158, 0x5005713c,
                                     0xedb88320, 0xf00f9344, 0xd6d6a3e8, 0xcb61b38c, 0x9b64c2b0, 0x86d3d2d4, 0xa00ae278, 0xbdbdf21c};
    crc = ~crc;
    while (n--) { crc ^= *p++; crc = nib[crc & 15] ^ (crc >> 4); crc = nib[crc & 15] ^ (crc >> 4); }
    return ~crc;
}
/* Recorded for the emulator and a later look from a running image (RAM, survives into the stock firmware's start only by luck). */
volatile uint32_t hook_status[4];
enum { ST_STOCK_NO_CARD = 1, ST_STOCK_NO_FILE, ST_STOCK_TOO_BIG, ST_STOCK_READ, ST_STOCK_FORMAT, ST_STOCK_BOARD, ST_STOCK_CRC,
       ST_STOCK_NO_SPI_ENTRY, ST_APX = 0x100 };

extern unsigned char hook_tramp_start[], hook_tramp_end[];
extern uint32_t hook_saved[32];
static FATFS fs;
static FIL file;

/* Returns 0 when nothing was started (the caller goes on to the stock application), else does not return. */
static int try_card(void) {
    if (f_mount(&fs, "0:", 1) != FR_OK) return ST_STOCK_NO_CARD;
    if (f_open(&file, BOOT_FILE, FA_READ) != FR_OK) return ST_STOCK_NO_FILE;
    uint32_t size = f_size(&file);
    if (size < sizeof(struct apx_header) || size > JOBS - STAGE) return ST_STOCK_TOO_BIG;
    UINT got = 0;
    if (f_read(&file, (void *)STAGE, size, &got) != FR_OK || got != size) return ST_STOCK_READ;
    f_close(&file);
    const uint8_t *s = (const uint8_t *)STAGE;
    const struct apx_header *h = (const struct apx_header *)s;
    if (h->magic != APX_MAGIC || h->version != 1 || !h->window_count || h->window_count > MAX_WINDOWS || !h->segment_count ||
        h->segment_count > MAX_SEGMENTS ||
        h->header_bytes != sizeof(*h) + h->window_count * sizeof(struct apx_window) + h->segment_count * sizeof(struct apx_segment) ||
        h->header_bytes > size)
        return ST_STOCK_FORMAT;
    const struct apx_window *w = (const struct apx_window *)(s + sizeof(*h));
    const struct apx_segment *g = (const struct apx_segment *)(w + h->window_count);
    struct apx_header copy = *h; copy.header_crc = 0;
    uint32_t crc = crc32(0, (const uint8_t *)&copy, sizeof(copy));
    crc = crc32(crc, (const uint8_t *)w, h->window_count * sizeof(*w));
    crc = crc32(crc, (const uint8_t *)g, h->segment_count * sizeof(*g));
    if (crc != h->header_crc) return ST_STOCK_FORMAT;
    if (strncmp(h->board, BOARD, sizeof(h->board))) return ST_STOCK_BOARD;
    for (uint32_t i = 0; i < h->window_count; ++i)
        if (w[i].base < CLAIM_START || w[i].base >= CLAIM_END || !w[i].length || w[i].length > CLAIM_END - w[i].base ||
            (i && w[i].base < w[i - 1].base + w[i - 1].length))
            return ST_STOCK_FORMAT;
    int spi_ok = 0;
    for (uint32_t i = 0; i < h->segment_count; ++i) {
        int inside = 0;
        for (uint32_t k = 0; k < h->window_count; ++k)
            if (g[i].address >= w[k].base && g[i].bytes <= g[i].memory_bytes &&
                g[i].memory_bytes <= w[k].base + w[k].length - g[i].address) inside = 1;
        if (!inside || g[i].offset > size || g[i].bytes > size - g[i].offset) return ST_STOCK_FORMAT;
        if (crc32(0, s + g[i].offset, g[i].bytes) != g[i].crc) return ST_STOCK_CRC;
        if (h->spi_entry >= g[i].address && h->spi_entry < g[i].address + g[i].bytes) spi_ok = 1;
    }
    if (!spi_ok || (h->spi_entry & 3)) return ST_STOCK_NO_SPI_ENTRY;
    /* the jobs: clear every window, then copy every segment from the staging; then the 32 saved registers */
    uint32_t *jobs = (uint32_t *)JOBS, n = 0, *job = jobs + 2;
    for (uint32_t i = 0; i < h->window_count; ++i) { job[0] = w[i].base; job[1] = 0; job[2] = w[i].length; job += 3; ++n; }
    for (uint32_t i = 0; i < h->segment_count; ++i) { job[0] = g[i].address; job[1] = STAGE + g[i].offset; job[2] = g[i].bytes; job += 3; ++n; }
    jobs[0] = n; jobs[1] = h->spi_entry;
    memcpy(job, hook_saved, 32 * 4);
    memcpy((void *)TRAMPOLINE, hook_tramp_start, hook_tramp_end - hook_tramp_start);
    hook_status[0] = ST_APX; hook_status[1] = h->spi_entry;
    sd_regs_restore();
    ((void (*)(uint32_t *))TRAMPOLINE)(jobs);
    __builtin_unreachable();
}

uint32_t hook_main(void) {
    feed();
    extern unsigned char __bss_start[], __bss_end[];
    for (unsigned char *p = __bss_start; p < __bss_end; ++p) *p = 0;
    ticks_prev = rd(0x9804) & 0x3fff;
    hook_status[2] = rd(0x8858); hook_status[3] = rd(0x9808) << 16 | ticks_prev;   /* PLL1 pair (0x1123 = 144 MHz) and the timer, as found */
    sd_regs_save();
    int why = try_card();                 /* returns only when the stock application is to start */
    hook_status[0] = why;
    sd_regs_restore();
    /* a failed read leaves a broken application: try again (the BootROM itself would have read the same bytes moments ago) */
    for (unsigned attempt = 0; attempt < 4; ++attempt) {
        int e = flash_read(STOCK_FLASH_OFFSET, (uint8_t *)STOCK_LOAD_ADDRESS, STOCK_LOAD_BYTES);
        hook_status[1] = attempt << 8 | (e & 255);
        if (!e) break;
    }
    return STOCK_ENTRY;
}
