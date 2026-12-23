/* photo-print: from a captured frame to the stock print buffer, and from the print buffer to the screen. Computation only (no register
 * access). Stock addresses: RAM addresses in re/stock-211646.dis (sh re/printer/dis.sh START END).
 *
 * What the stock firmware does with a photo it has just taken (0x0204bdd8, called at 0x02009780) or a file (0x0204bc00):
 *   1. 0x02049b14 decodes the JPEG with the hardware decoder straight to the print size: for a picture wider than tall (not 4032 wide) the
 *      size is width = (3 * w * 128 / h) & ~31 (0x02049d18..0x02049d30), height 384 (0x02049d34); 640 x 480 gives 512 x 384. Its output is
 *      the decoded picture's planes; the print uses the first, the luma (Y): that is the grey.
 *   2. 0x0204ba54 stretches the contrast of that luma plane (below).
 *   3. The gray job 0x0204ae8c is called with that buffer, width = the picture's width (printed lines), height = its height (head dots),
 *      print mode 0 (gray): no halftone (0x0204b7d4 runs only in mode 1, 0x0204bd18), no sharpening.
 * Here the picture comes from the capture block as a 640 x 480 NV21 frame, not a JPEG; step 1 is a bilinear scaling of its luma plane by
 * 4/5 (simpler than the decoder's scaler, whose filter is not known), steps 2 and 3 are the stock's.
 */
#include <string.h>
#include "photo.h"

/* Bilinear, 8-bit fractions: output pixel (t, k) samples the source at (1.25 t + 0.125, 1.25 k + 0.125), the centre of its 1.25 x 1.25
 * footprint. Rows and columns of the source used stay within 0..639 and 0..479 (checked by the _Static_assert). */
_Static_assert(((PHOTO_PRINT_W - 1u) * 320u + 32u) / 256u + 1u < PHOTO_CAPTURE_W && ((PHOTO_PRINT_H - 1u) * 320u + 32u) / 256u + 1u < PHOTO_CAPTURE_H,
               "the bilinear samples stay inside the capture");
_Static_assert(PHOTO_CAPTURE_W * 4u == PHOTO_PRINT_W * 5u && PHOTO_CAPTURE_H * 4u == PHOTO_PRINT_H * 5u, "scale 4/5 both ways");
static void scale_4_5(const uint8_t *luma, uint8_t *out) {
    for (unsigned k = 0; k < PHOTO_PRINT_H; ++k) {
        const unsigned sy = k * 320u + 32u, y0 = sy >> 8, fy = sy & 255u;
        const uint8_t *r0 = luma + y0 * PHOTO_CAPTURE_PITCH, *r1 = r0 + PHOTO_CAPTURE_PITCH;
        uint8_t *o = out + k * PHOTO_PRINT_W;
        for (unsigned t = 0; t < PHOTO_PRINT_W; ++t) {
            const unsigned sx = t * 320u + 32u, x0 = sx >> 8, fx = sx & 255u;
            const unsigned top = r0[x0] * (256u - fx) + r0[x0 + 1u] * fx, bottom = r1[x0] * (256u - fx) + r1[x0 + 1u] * fx;
            o[t] = (uint8_t)((top * (256u - fy) + bottom * fy + 32768u) >> 16);
        }
    }
}

/* Stock 0x0204ba54(buffer r3, width r4, height r5), register names in the comments:
 *   0x0204ba7c..0x0204bac0  hist[64] = 0; for each of the n = width * height bytes: hist[v >> 2]++ (andi 0xfc as a word offset)
 *   0x0204bac4..0x0204bad0  r3 = 2n / 100 (unsigned)
 *   0x0204bad4..0x0204bb08  from bin 0 up, sum; the first bin i where the sum exceeds r3 (sfleu fails): r8 = (4 i) & 0xfc; none: r8 = 255
 *   0x0204bb0c..0x0204bb4c  from bin 63 down, sum; the first bin i where it exceeds r3: r6 = (4 i + 3) & 0xff; none: r6 = 0
 *   0x0204bb50..0x0204bb5c  r6 = r6 - r8; 0 -> 1
 *   0x0204bb60..0x0204bb6c  r11 = (r6 + 5) / 10 (unsigned), r12 = r6 >> 1 (logical)
 *   0x0204bb7c..0x0204bbe0  per byte: v = byte - r8 + r11 (signed); < 0 -> 0; > r6 (signed) -> r6; out = (v * 215 + r12) / r6 (unsigned) + 20;
 *                           <= 19 (unsigned) -> 20; > 235 -> 235 */
void photo_stock_stretch(uint8_t *buffer, unsigned width, unsigned height, unsigned *lo, unsigned *hi) {
    uint32_t hist[64];
    memset(hist, 0, sizeof hist);
    const uint32_t n = width * height;
    for (uint32_t i = 0; i < n; ++i) ++hist[buffer[i] >> 2];
    const uint32_t cut = (n + n) / 100u;
    uint32_t sum = 0, low = 255u, high = 0u;
    for (unsigned i = 0; i < 64u; ++i) { sum += hist[i]; if (sum > cut) { low = (4u * i) & 0xfcu; break; } }
    sum = 0;
    for (int i = 63; i >= 0; --i) { sum += hist[i]; if (sum > cut) { high = (4u * (unsigned)i + 3u) & 0xffu; break; } }
    *lo = low; *hi = high;
    uint32_t range = high - low;                      /* may wrap when low > high (stock does the same; then every byte gives 20) */
    if (range == 0u) range = 1u;
    const uint32_t offset = (range + 5u) / 10u, half = range >> 1;
    for (uint32_t i = 0; i < n; ++i) {
        int32_t v = (int32_t)buffer[i] - (int32_t)low + (int32_t)offset;
        if (v < 0) v = 0;
        else if (v > (int32_t)range) v = (int32_t)range;
        uint32_t out = ((uint32_t)v * 215u + half) / range + 20u;
        buffer[i] = (uint8_t)(out <= 19u ? 20u : out > 235u ? 235u : out);
    }
}

void photo_make_print_buffer(const uint8_t *luma, uint8_t *out, unsigned *lo, unsigned *hi) {
    scale_4_5(luma, out);
    photo_stock_stretch(out, PHOTO_PRINT_W, PHOTO_PRINT_H, lo, hi);
}

void photo_to_screen(const uint8_t *print, uint8_t *planes, unsigned w, unsigned h, unsigned pitch) {
    for (unsigned y = 0; y < h; ++y) {
        const uint8_t *row = print + (y * PHOTO_PRINT_H / h) * PHOTO_PRINT_W;
        uint8_t *o = planes + y * pitch;
        for (unsigned x = 0; x < w; ++x) o[x] = row[x * PHOTO_PRINT_W / w];
    }
    memset(planes + pitch * h, 128, pitch * h / 2u);
}
