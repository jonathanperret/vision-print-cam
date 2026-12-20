#include "emu.h"
#include <stdlib.h>
#include <zlib.h>
static void chunk(FILE *f, const char *type, const uint8_t *data, uint32_t length) {
    uint8_t h[8] = { length >> 24, length >> 16, length >> 8, length, type[0], type[1], type[2], type[3] };
    uint32_t crc = crc32(crc32(0, h + 4, 4), data, length);
    uint8_t t[4] = { crc >> 24, crc >> 16, crc >> 8, crc };
    fwrite(h, 1, 8, f); if (length) fwrite(data, 1, length, f); fwrite(t, 1, 4, f);
}
int png_write(const char *path, const uint32_t *argb, unsigned width, unsigned height, unsigned scale) {
    unsigned w = width * scale, h = height * scale;
    size_t raw_size = (size_t)(w * 3 + 1) * h; uint8_t *raw = malloc(raw_size), *q = raw;
    for (unsigned y = 0; y < h; ++y) {
        *q++ = 0;
        for (unsigned x = 0; x < w; ++x) { uint32_t p = argb[(y / scale) * width + x / scale]; *q++ = p >> 16; *q++ = p >> 8; *q++ = p; }
    }
    uLongf packed_size = compressBound(raw_size); uint8_t *packed = malloc(packed_size);
    if (compress2(packed, &packed_size, raw, raw_size, 6) != Z_OK) { free(raw); free(packed); return -1; }
    FILE *f = fopen(path, "wb"); if (!f) { free(raw); free(packed); return -1; }
    static const uint8_t signature[8] = { 0x89, 'P', 'N', 'G', 13, 10, 26, 10 };
    uint8_t ihdr[13] = { w >> 24, w >> 16, w >> 8, w, h >> 24, h >> 16, h >> 8, h, 8, 2, 0, 0, 0 };
    fwrite(signature, 1, 8, f); chunk(f, "IHDR", ihdr, 13); chunk(f, "IDAT", packed, (uint32_t)packed_size); chunk(f, "IEND", NULL, 0);
    fclose(f); free(raw); free(packed); return 0;
}
