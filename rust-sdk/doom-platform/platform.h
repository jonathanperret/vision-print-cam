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
/* The CPU at 192 MHz in place of 144 until the program ends, however it ends. Before platform_start(). 0: it stays at 144. */
int platform_faster(void);
/* The watchdog, USB, the end of a picture's transfer, and the function given to platform_on_service. */
void platform_service(void);
/* `f` is called by every platform_service(), also by those inside platform_screen_send(). It must not call platform_service() itself. */
void platform_on_service(void (*f)(void));
/* The end: back to the camera application if it started the program, or else the camera turns off. The screen goes dark at once; waits until POWER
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
/* The panel is refreshed column by column, from the right to the left, so whatever moves in pictures sent as above shows a slanted edge. In pictures sent as
 * below nothing does. Their planes are for `rows` rows of the screen (even, 224 at most) from row `from` (even), and in the panel's order: column x of the
 * picture is line 319 - x, from the top down (chroma: line 159 - x / 2). platform_screen_planes_turned returns the bytes from a line to the next, or 0. The
 * rest of the screen stays as it is. Sending waits for the picture before, then 7 ms at most, mostly nothing; the first one takes a tenth of a second
 * more. These planes and those above share their memory: neither keeps a picture when the other kind is asked for. */
size_t platform_screen_planes_turned(size_t from, size_t rows, uint8_t **luma, uint8_t **chroma);
int platform_screen_send_turned(size_t from, size_t rows);
/* The same with colour numbers in place of NV21: a byte a pixel, `rows` bytes (a multiple of 4, 240 at most) from a line to the next, looked up by the screen's hardware
 * in `palette`. Every pixel has its own colour, and there is less to write. A byte at place 3, 7, 11.. of its line must not be 255: the hardware would take it
 * for a run of equal pixels. The palette counts from the picture it is sent with; it stays where it is as long as the program runs, and can be written at any
 * time. platform_screen_colours_turned returns the picture to draw in, or 0. */
#define PLATFORM_COLOUR(r, g, b) (31u << 16 | ((r) * 31u + 127u) / 255u << 11 | ((g) * 63u + 127u) / 255u << 5 | ((b) * 31u + 127u) / 255u)
uint8_t *platform_screen_colours_turned(size_t from, size_t rows);
int platform_screen_send_colours_turned(size_t from, size_t rows, const uint32_t palette[256]);

/* The keys held now, as printed on the camera: UP, DOWN and POWER are left of the screen, BACK, M and PRINT right of it, SHUTTER on top. Ask once per
 * picture: it takes half a millisecond, looks at the keys at most every 10 ms, and a key counts once two looks agree. Told apart: any two or three
 * without UP; UP, or UP and SHUTTER, with BACK or M; on a camera whose calibration has DOWN and PRINT beside UP, those too, and UP with two of BACK, M, PRINT
 * and DOWN but the last two together. Not told: UP and SHUTTER with DOWN or PRINT, and anything beside POWER, which hides all the others. The camera's own calibration (the camera application's settings) is read when the card is mounted. Keys pressed
 * from the computer (tools/camtest.py) are in it. */
enum {
    PLATFORM_KEY_UP = 1, PLATFORM_KEY_DOWN = 2, PLATFORM_KEY_BACK = 4, PLATFORM_KEY_M = 8, PLATFORM_KEY_SHUTTER = 16, PLATFORM_KEY_PRINT = 32,
    PLATFORM_KEY_POWER = 64,
};
uint32_t platform_keys(void);

/* The speaker: 16-bit mono at 8000, 16000 or 32000 Hz, read from RAM while it plays, a block at a time and one more waiting. Blocks are aligned to
 * 32 bytes, of 16 to 32768 samples, a multiple of 16. These return 0 for no (not started, wrong block, too late). */
int platform_speaker_start(void);
/* 0 to 100. Without this call it is the volume of the camera application's settings, read each time the card is mounted, or 70 if the card has none. */
void platform_speaker_volume(unsigned percent);
int platform_speaker_playing(void);
/* Starts with this block; when nothing plays. */
int platform_speaker_play(const int16_t *samples, size_t count, unsigned rate);
/* Whether the place of the waiting block is free. The block before the one that plays may then be written again. */
int platform_speaker_ready(void);
int platform_speaker_queue(const int16_t *samples, size_t count);

/* The memory card, FAT or exFAT. One file is open at a time. Paths are from the top folder, in UTF-8, with or without a slash before them, capitals or not:
 * "APPS/doom1.wad". No call returns before it is done, and none calls platform_service() or the function given to platform_on_service: between
 * long reads, the program does. The speaker goes on with the blocks it has. */
enum {
    PLATFORM_CARD_OK = 0,
    PLATFORM_CARD_NONE = -1,        /* no card, or it does not answer */
    PLATFORM_CARD_UNREADABLE = -2,  /* no FAT or exFAT volume on it, or a damaged one */
    PLATFORM_CARD_NOT_FOUND = -3,   /* no such file or folder */
    PLATFORM_CARD_FULL = -4,
    PLATFORM_CARD_READ_ONLY = -5,   /* the card or the file */
    PLATFORM_CARD_FAILED = -6,      /* the card failed during a transfer */
    PLATFORM_CARD_WRONG = -7,       /* a call that cannot be: nothing mounted, no file open, a bad path */
};
/* Mounted already: PLATFORM_CARD_OK. A card that was taken out: unmount, then mount again. */
int platform_card_mount(void);
/* Closes the file too. The card may be taken out after this. platform_exit() does it as well. */
int platform_card_unmount(void);
/* For reading. The file open before is closed. */
int platform_file_open(const char *path);
/* 0 if none is open. */
uint32_t platform_file_length(void);
/* From the start; past the end: to the end. */
int platform_file_seek(uint32_t position);
/* The bytes read, fewer than `length` only at the end of the file, or one of the errors. Fastest from a multiple of 512 in the file to an address that
 * is a multiple of 16: whole sectors then go straight there. */
int32_t platform_file_read(void *to, size_t length);
void platform_file_close(void);
/* The whole of a small file, new or in place of the one there, safely on the card when this returns. Its folder must exist; the file must not be open. It is
 * written beside the old one first, as PATH.new, then takes its name: if the power goes in between, one of the two is whole. */
int platform_file_replace(const char *path, const void *data, size_t length);
#endif
