/* The Vision Print Camera 211646 for a program in C: the static library made of this folder (src/lib.rs), on our Rust drivers.
 *
 * The library has the entry point. It sets up the stack, caches, clock, watchdog and heap, clears .bss, and calls the program's
 * `int main(void)`, which begins with platform_start(). Link with ../apx/apx.ld. The library also has malloc, calloc and free, and the
 * compiler's multiply and divide functions; the rest of the C library is the program's to bring.
 *
 * Everything is polled: call platform_service() every few milliseconds. No interrupts, no threads. */
#ifndef PLATFORM_H
#define PLATFORM_H
#include <stddef.h>
#include <stdint.h>

/* The log, the USB debug link, the keys and the screen (about 0.5 s; dark until the first picture). Once, first of all. */
void platform_start(void);
/* The watchdog, USB, the end of a picture's transfer, and the function given to platform_on_service. */
void platform_service(void);
/* `f` is called by every platform_service(), also by those inside platform_screen_send(). It must not call platform_service() itself. */
void platform_on_service(void (*f)(void));
/* The end: back to the card launcher if it started the program, or else the camera turns off. The screen goes dark at once; waits until POWER
 * is let go. */
void platform_exit(void) __attribute__((noreturn));
/* 16 characters: a checksum of the program. */
const char *platform_build_id(void);

/* 32768 per second. */
uint32_t platform_ticks(void);

/* To the log, which the computer reads over USB (the emulator prints it). */
void platform_log(const char *text, size_t length);

/* Pictures: NV21, 320 x 240, V before U, both planes with rows of 320 bytes and aligned to 32. platform_screen_planes gives those to draw the next one in; they
 * are not cleared, and hold the picture before the last one. platform_screen_send sends it and returns at once unless the picture
 * before is still under way; 0 if that lasted 100 ms and the picture was given up (the planes stay the same then). */
enum { PLATFORM_SCREEN_WIDTH = 320, PLATFORM_SCREEN_HEIGHT = 240 };
int platform_screen_planes(uint8_t **luma, uint8_t **chroma);
int platform_screen_send(void);

/* What the key ladder reads now (0 to 1023, 1023: no key), in about 0.1 ms; -1 if the converter does not answer. Keys pressed from the
 * computer (tools/camtest.py) are in it. Several keys at once: re/keys/README.md. */
int platform_ladder(void);

/* The speaker: 16-bit mono at 8000, 16000 or 32000 Hz, read from RAM while it plays, a block at a time and one more waiting. Blocks are aligned to
 * 32 bytes, of 16 to 32768 samples, a multiple of 16. These return 0 for no (not started, wrong block, too late). */
int platform_speaker_start(void);
void platform_speaker_volume(unsigned percent);
int platform_speaker_playing(void);
/* Starts with this block; when nothing plays. */
int platform_speaker_play(const int16_t *samples, size_t count, unsigned rate);
/* Whether the place of the waiting block is free. The block before the one that plays may then be written again. */
int platform_speaker_ready(void);
int platform_speaker_queue(const int16_t *samples, size_t count);
#endif
