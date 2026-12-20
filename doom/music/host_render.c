/* Host test: render a track to a 16-bit mono WAV and report level, clipping and the busiest voice count. cc -O2 host_render.c music_fm.c */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "music_fm.h"
#include "music_data.inc"
int main(int argc, char **argv)
{
    const char *which = argc > 1 ? argv[1] : "e1m1";
    const unsigned seconds = argc > 2 ? (unsigned)atoi(argv[2]) : 60, rate = 16000, block = 1024;
    const uint8_t *track = mus_e1m1_score; unsigned length = sizeof mus_e1m1_score;
    if (!strcmp(which, "introa")) { track = mus_introa_score; length = sizeof mus_introa_score; }
    mus_init(genmidi_instruments); mus_volume(8); mus_play(track, length, argc > 3);
    const unsigned total = seconds * rate;
    int16_t *pcm = malloc(total * 2); int32_t sum[1024]; unsigned n = 0, clipped = 0; long long energy = 0; int peak = 0;
    while (n < total && mus_playing()) {
        memset(sum, 0, sizeof sum); mus_render(sum, block);
        for (unsigned i = 0; i < block && n < total; i++, n++) {
            int s = sum[i]; if (abs(s) > peak) peak = abs(s);
            if (s > 32767) { s = 32767; clipped++; } if (s < -32768) { s = -32768; clipped++; }
            pcm[n] = (int16_t)s; energy += (long long)s * s;
        }
    }
    unsigned hdr[11] = {0x46464952, 36 + n * 2, 0x45564157, 0x20746d66, 16, 0x00010001, rate, rate * 2, 0x00100002, 0x61746164, n * 2};
    FILE *f = fopen(argc > 4 ? argv[4] : "out.wav", "wb"); fwrite(hdr, 4, 11, f); fwrite(pcm, 2, n, f); fclose(f);
    double rms = 0; for (long long e = energy / (n ? n : 1); rms * rms < e; rms += 1);
    printf("%s: %u samples (%.1f s), peak %d, rms about %.0f, clipped %u, ended %s\n", which, n, n / (double)rate, peak, rms, clipped, mus_playing() ? "no (cut)" : "yes");
    return 0;
}
