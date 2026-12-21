/* The original C of Pocket Dimensional 1000, compiled as it is (core/hunt.c with lcd.h and sound.h) behind names the check calls.
 * PD_UPSTREAM points at a checkout of github.com/juliendorra/pocket-dimensional-1000 (build.rs). Nothing of it is copied here. */
#include "hunt.c"
#include "lcd.h"
#include "sound.h"
void ref_lcd(uint16_t *out, const uint8_t *p, int x, int y, unsigned code, int fr) { lcd_draw(out, p, x, y, code, fr); }
unsigned ref_sound(int16_t *pcm, unsigned cue, unsigned level) { return render_sound(pcm, cue, level); }
