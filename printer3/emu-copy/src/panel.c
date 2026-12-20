/* NV3030B panel, 240 x 320, on the 8-bit MCU bus: the MIPI-DCS subset the images use.
 * Memory is kept in the panel's own coordinates. MADCTL as on the ST7789 the SDK driver was written for: MV exchanges
 * column and row, then MX mirrors the 240 axis and MY the 320 axis. With MADCTL 0xa0 that puts a 320x240 picture upright
 * for the mounting the owner described (origin top right, 240 axis down, 320 axis right to left), which is what he saw. */
#include "emu.h"

static uint16_t gram[PANEL_W * PANEL_H];
static unsigned command, count, madctl, colmod = 0x55, inverted, display_on, sleeping = 1;
static unsigned xs, xe = PANEL_W - 1, ys, ye = PANEL_H - 1, col, row, pixel_byte; static uint32_t pixel;
static uint8_t args[4];
uint64_t panel_pixels;

void panel_hw_reset(void) {
    command = count = madctl = inverted = display_on = 0; sleeping = 1; colmod = 0x66;
    xs = ys = 0; xe = PANEL_W - 1; ye = PANEL_H - 1;
    if (verbose) emu_log("panel: hardware reset");
}
static void put_pixel(unsigned value) {
    unsigned px, py;
    if (madctl & 0x20) { px = row; py = col; } else { px = col; py = row; }
    if (madctl & 0x40) px = PANEL_W - 1 - px;
    if (madctl & 0x80) py = PANEL_H - 1 - py;
    if (madctl & 0x08) value = (value & 0x07e0) | (value >> 11) | ((value & 31) << 11);   /* BGR */
    if (px < PANEL_W && py < PANEL_H) gram[py * PANEL_W + px] = (uint16_t)value;
    ++panel_pixels;
    if (++col > xe) { col = xs; if (++row > ye) row = ys; }
}
void panel_byte(unsigned value, int is_data) {
    value &= 255;
    if (!is_data) {
        command = value; count = 0;
        switch (value) {
        case 0x01: panel_hw_reset(); break;
        case 0x10: sleeping = 1; break;
        case 0x11: sleeping = 0; break;
        case 0x20: inverted = 0; break;
        case 0x21: inverted = 1; break;
        case 0x28: display_on = 0; break;
        case 0x29: display_on = 1; break;
        case 0x2c: col = xs; row = ys; pixel_byte = 0; pixel = 0; break;
        case 0x3c: pixel_byte = 0; pixel = 0; break;
        case 0x2a: case 0x2b: case 0x36: case 0x3a: case 0x35: case 0x34: case 0x00: break;
        default: if (verbose > 1 && log_once(30, value)) emu_log("panel: command %02x accepted and ignored (vendor set-up)", value);
        }
        return;
    }
    switch (command) {
    case 0x2a: case 0x2b:
        if (count < 4) args[count] = (uint8_t)value;
        if (++count == 4) {
            unsigned first = args[0] << 8 | args[1], last = args[2] << 8 | args[3];
            if (command == 0x2a) { xs = first; xe = last; } else { ys = first; ye = last; }
        }
        break;
    case 0x36: madctl = value; break;
    case 0x3a: colmod = value;
        if ((value & 7) != 5 && (value & 7) != 6 && log_once(31, value)) emu_log("panel: pixel format %02x not modelled (16 bit assumed)", value);
        break;
    case 0x2c: case 0x3c:
        pixel = pixel << 8 | value;
        if ((colmod & 7) == 6) {                       /* 18 bit: three bytes, six bits each in the top of the byte */
            if (++pixel_byte == 3) { put_pixel(((pixel >> 19) & 31) << 11 | ((pixel >> 10) & 63) << 5 | ((pixel >> 3) & 31)); pixel_byte = 0; pixel = 0; }
        } else if (++pixel_byte == 2) { put_pixel(pixel & 0xffff); pixel_byte = 0; pixel = 0; }
        break;
    default: break;                                    /* parameters of vendor commands */
    }
}
/* The picture as seen with the camera held normally: view (x, y) is panel (y, 319 - x). */
void panel_render(uint32_t *argb, int backlight) {
    int lit = backlight && display_on && !sleeping;
    for (unsigned y = 0; y < VIEW_H; ++y)
        for (unsigned x = 0; x < VIEW_W; ++x) {
            unsigned p = gram[(PANEL_H - 1 - x) * PANEL_W + y];
            if (inverted) p ^= 0xffff;
            unsigned r = (p >> 11) & 31, g = (p >> 5) & 63, b = p & 31;
            r = r << 3 | r >> 2; g = g << 2 | g >> 4; b = b << 3 | b >> 2;
            argb[y * VIEW_W + x] = lit ? 0xff000000u | r << 16 | g << 8 | b : 0xff000000u;
        }
}
