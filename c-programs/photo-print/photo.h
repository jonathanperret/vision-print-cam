/* photo-print: from a captured frame to the stock print buffer, and from the print buffer to the screen. Computation only: no register
 * access (check_disasm.py checks that this file has no l.mtspr). See photo.c and NOTES.md. */
#ifndef PHOTO_H
#define PHOTO_H
#include <stdint.h>

#define PHOTO_CAPTURE_W 640u        /* the capture: the scaler's output at the sensor's full 640 x 480 (stock profile of ID 39) */
#define PHOTO_CAPTURE_H 480u
#define PHOTO_CAPTURE_PITCH 640u
#define PHOTO_PRINT_W 512u          /* = printed lines: stock 0x02049cfc..0x02049d30 for a picture wider than tall, not 4032 wide:
                                     * width = (3 * w * 128 / h) & ~31 = 512 for 640 x 480 */
#define PHOTO_PRINT_H 384u          /* = head dots: stock 0x02049d34 */

/* The stock print buffer from the luma plane of a 640 x 480 capture: scaled to 512 x 384 (bilinear; stock: the JPEG decoder's own
 * scaler, 0x0203ceb8) and contrast-stretched as stock 0x0204ba54 does. out[k * 512 + t] = picture row k (= head dot k), column t (= printed
 * line t). Returns the stretch's low and high bounds through *lo and *hi (stock r8 and r6 before the subtraction). */
void photo_make_print_buffer(const uint8_t *luma, uint8_t *out, unsigned *lo, unsigned *hi);
/* Stock 0x0204ba54 (contrast stretch), instruction for instruction in C: 64-bin histogram, 2 % cut at each end, output 20..235. */
void photo_stock_stretch(uint8_t *buffer, unsigned width, unsigned height, unsigned *lo, unsigned *hi);
/* The print buffer drawn into an NV21 frame of w x h at this pitch, nearest sample, grey (chroma 128): the screen shows these very bytes. */
void photo_to_screen(const uint8_t *print, uint8_t *planes, unsigned w, unsigned h, unsigned pitch);
#endif
