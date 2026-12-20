/* vpcemu - emulator for the Vision Print Camera 211646 (AppoTech JT5295). See ../README.md. */
#ifndef EMU_H
#define EMU_H
#include <stdint.h>
#include <stddef.h>
#include <stdio.h>
#include <string.h>

#define DDR_BASE   0x02000000u
#define DDR_SIZE   0x00400000u
#define SRAM_SIZE  0x00010000u      /* on-chip RAM from address 0; real size unverified (the loader's stack is at 0x4f6c) */
#define ROM_BASE   0x00100000u
#define ROM_SIZE   0x00010000u
#define ROM_RETURN 0x00102564u      /* BootROM 0xCB helper: the instruction after its l.jalr r6 */
#define ROM_LOADER 0x0010385cu      /* BootROM loader entry the SDK jumps to (apx_bootrom) */
#define LOADER_SP  0x00004f00u      /* a little below the loader's initial stack 0x4f6c (BootROM 0x104864) */
#define TICK_PS    30517578ull      /* one 32768 Hz reference tick in picoseconds */

enum { RUNNING = 0, STOP_RETURN, STOP_LOADER, STOP_ROM, STOP_FAULT, STOP_WDT_RESET, STOP_POWER_OFF, STOP_QUIT };
extern const char *const stop_names[];

/* cpu.c */
extern uint32_t R[32], PC;
extern int cpu_F;
extern uint64_t cycles, insns;
extern uint8_t *ddr, *sram, *rom;
extern int stop_reason;
void cpu_init(void);
void cpu_run(uint64_t until_cycle);
uint8_t *mem_ptr(uint32_t address, uint32_t length, int writing);   /* NULL when outside the modelled memory */
int log_once(unsigned kind, uint32_t address);                        /* 1 the first time this (kind,address) is seen */
void emu_log(const char *format, ...) __attribute__((format(printf, 1, 2)));
extern int verbose;

/* soc.c */
extern uint32_t SPRV[0x10000];
extern uint32_t cpu_hz;
extern uint64_t frames_dma, bytes_pio;
uint64_t now_ps(void);
void soc_init(void);
uint32_t spr_read(uint32_t spr);
void spr_write(uint32_t spr, uint32_t value);
void soc_service(void);               /* call regularly (every emulated millisecond): audio */
void soc_set_key_adc(unsigned value); /* what ADC channel 3 reads */
void soc_head_finish(void);           /* printer4 copy: closes the VPCEMU_HEAD log */
int soc_backlight(void);
int soc_flash_load(const char *path);
int soc_wav_open(const char *path);
void soc_wav_close(void);
extern void (*audio_sink)(const int16_t *samples, unsigned count, unsigned rate);

/* panel.c */
#define PANEL_W 240
#define PANEL_H 320
#define VIEW_W 320
#define VIEW_H 240
void panel_hw_reset(void);
void panel_byte(unsigned value, int is_data);
void panel_render(uint32_t *argb, int backlight);     /* VIEW_W x VIEW_H, as seen with the camera held normally */
extern uint64_t panel_pixels;

/* png.c */
int png_write(const char *path, const uint32_t *argb, unsigned width, unsigned height, unsigned scale);
#endif
