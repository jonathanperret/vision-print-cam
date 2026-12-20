/*
 * music_fm.h - DOOM music (MUS scores) on a small two-operator FM synthesizer.
 *
 * Portable C, integers only, no library calls. The caller owns the sound output: it asks for samples with mus_render(), which ADDS the
 * music to a buffer of 32-bit sums that it then clips to 16 bits together with its own sound effects.
 */
#ifndef MUSIC_FM_H
#define MUSIC_FM_H
#include <stdint.h>

void mus_init(const uint8_t *genmidi_instruments);            /* 175 records of 36 bytes, see music/gen_tables.py */
void mus_play(const uint8_t *score, unsigned length, int looping);   /* a complete MUS lump; it must stay valid while it plays */
void mus_stop(void);
void mus_pause(int paused);
void mus_volume(int volume);                                  /* 0..15, DOOM's music volume */
int  mus_playing(void);
void mus_render(int32_t *sum, unsigned samples);              /* 16 kHz mono; adds to sum[0..samples-1] */
#endif
