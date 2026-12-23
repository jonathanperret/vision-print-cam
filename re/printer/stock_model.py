#!/usr/bin/env python3
"""Model of the stock printer driver of the Vision Print Camera 211646, from static analysis of
dumps/stock-flash.bin (application at RAM 0x02000000, see re/stock-211646.dis). Host-only: touches no device.

Every constant is followed by the address it was read from. Times are NOMINAL: the driver times
everything with the same 7-instruction busy loop as the stock delay_ms (0x020272d8), which runs
16000 iterations per millisecond by the vendor's own constant; nothing here was measured.

  python3 re/printer/stock_model.py            prints the tables below
"""
import math

ITER_NS = 1e6 / 16000            # 0x020272d8: delay_ms(n) = n*16000 iterations of the same loop
def delay20_us(n):  return n * 20 * ITER_NS / 1000    # 0x020499c0: n*20 iterations (strobe, settle)
def delay500_us(n): return n * 500 * ITER_NS / 1000   # 0x02049984: n*500 iterations (motor)

# Pins (0x0204a9dc init, 0x0204a454 power, 0x02049a00 strobe, 0x0204ab68 print loop)
PINS = {
    "power  PB6": "high = head/motor/paper-sensor supply on",
    "strobe PA9": "high = heating (SPR 0x8000 bit 9)",
    "latch  PB5": "idle high, pulsed low after each shifted line (SPR 0x8004 bit 5)",
    "clock  PD13": "idle low, pulsed high per bit (SPR 0x800c bit 13); shared with the I2C controller",
    "data   PD15": "high = dot heated (SPR 0x800c bit 15); shared with the I2C controller",
    "motor  PD0, PE10, PA3, PE11": "phases A+, A-, B+, B-; all low = off",
    "paper  PA7": "input, high = no paper (also the status LED output outside printing)",
    "thermistor PA6": "input with pull-up, ADC channel 1",
}

# Stock functions (RAM addresses in re/stock-211646.dis; flash offset = RAM - 0x01ffde00). None is byte-identical to a
# Silvergear function except the 20-iteration delay (Silvergear 0x02051684). Silvergear counterpart in brackets.
FUNCTIONS = {
    0x0204a9dc: "GPIO init, called once at boot from 0x020002a4: PB6 low, high for delay20(500), low; phases low; "
                "PB5 high; PA9 low and then PA9 HIGH (stays high until the first strobe ends) [0x02054188, which ends PA9 low]",
    0x0204a454: "supply: phases low, then PB6 = arg, delay500(20) when switching on [0x02051800]",
    0x02049a00: "strobe: PA9 high, delay20(count), PA9 low [0x02051dd8/0x02051dfc, timer 3 there]",
    0x02049a48: "PA6 input pull-up, one ADC channel 1 read, band 0..8 [0x020516c4, other thresholds]",
    0x02049aec: "paper: gpio_read(A, 0x80) [0x02052510]",
    0x0204a4e8: "motor half-step while printing, argument = pass number, acts at 0/16/32/48 [0x02052060]",
    0x0204a75c: "four half-steps, delay500(50) after each [0x0205bf08/0x0205bf8c]",
    0x0204ab68: "gray line loop: per image column two half-lines (odd dots, even dots) of 32 passes: shift 384 bits, "
                "latch, strobe; watchdog and paper check after each half-line [0x0205c024]",
    0x0204ae8c: "gray job: PA7 input, PB6 high, PD15/PD13 outputs low, paper, temperature, battery level, print, "
                "feed 320 half-steps, supply off, LED ioctl [0x0205265c]",
    0x0204b054: "binary job (print mode 1): same frame, 64 passes per line at threshold 128, fixed count [0x02052944]",
    0x0204b40c: "third job variant (4 strobes per line, count = dots*k + base): no caller, dead code",
    0x02049fe0: "save and mask 13 interrupt sources (SPR 0x4800) around a job, restore afterwards",
    0x02033304: "I2C controller off before a job (PD13/PD15 are its pins); 0x020332d8 turns it back on at 200 kHz",
    0x02049b14: "JPEG to gray buffer: header 0x0203c4dc, size 0x0203cb68, decode 0x0203ceb8, optional second scaler pass",
    0x0204ba54: "contrast stretch: 64-bin histogram, 2 % clipped at each end, output 20..235",
    0x0204b7d4: "halftone for print mode 1 (0x02020180, 0x02020954): not decoded",
    0x0204bc00: "print a file handle (size >= 512; above 256000 bytes only the first 204800 are read)",
    0x0204bdd8: "print a JPEG held in memory (photo just taken)",
    0x0204bee0: "print a raw frame scaled to 672 x 384 by 0x0203f0c4",
}
# Job return codes: 0 done, 8 no paper (PA7 high), 9 too hot (band 8), 10 wrong mode, 11 battery level 1, 255 refused.
# Callers: 0x02009780/0x020098f4 (function 0x02009460.., capture screen) and 0x0200c470/0x0200c620 (0x0200bc24.., playback).
# Arguments come from the settings block 0x02083d24: +1 battery level (4 at boot), +123 print mode, +124 density.

# Half-step sequence (PD0, PE10, PA3, PE11): 0x0204a4e8 while printing, 0x0204a75c for feeding.
MOTOR = [(1,0,1,0),(0,0,1,0),(0,1,1,0),(0,1,0,0),(0,1,0,1),(0,0,0,1),(1,0,0,1),(1,0,0,0)]
HALF_STEPS_PER_LINE = 4          # one at passes 0 and 16 of each of the two half-lines
FEED_AFTER_PRINT_HALF_STEPS = 40 * 2 * 4   # 0x0204afb8: 40 x (two calls of 0x0204a75c)
DOTS_PER_LINE = 384

def temperature_band(adc):
    """0x02049a48: one ADC channel 1 conversion, PA6 pulled up. 8 = too hot, printing refused."""
    for limit, band in ((404,8),(449,7),(499,6),(549,5),(599,4),(649,3),(699,2),(749,1)):
        if adc <= limit: return band
    return 0

def gray_count(dots, band, battery_level, density):
    """0x0204abd0..0x0204acc4 and 0x0204adf0..0x0204ae0c. dots = dots set in this pass (0..384)."""
    if band == 8: raise ValueError("refused (returns 255)")
    t = {7:-8, 6:-8, 5:4, 4:8, 3:16, 2:20, 1:20, 0:24}[band]
    b = 0 if battery_level > 3 else {3:9, 2:12, 1:15, 0:24}[battery_level]
    return min(8000, (dots >> 3) + 3 * (t + b + 8 + 9 * density))

def binary_count(band, battery_level, density):
    """0x0204b148..0x0204b224 (print mode 1): the same count for all 64 passes of a line."""
    t = {7:24, 6:24, 5:30, 4:36, 3:42, 2:48, 1:54, 0:60}[band]
    b = 0 if battery_level > 3 else {3:6, 2:12, 1:18, 0:24}[battery_level]
    return b + 18 + t + 30 * density

def gray_passes(pixel):
    """Gray mode: pass p (0..31) heats a dot when pixel <= 8*p (0x0204abb4 table, 0x0204ad6c)."""
    return sum(1 for p in range(32) if pixel <= 8 * p)

def ntc_celsius(adc):
    """ASSUMPTION, not from this dump: the Silvergear's thermistor model (R25/Rpull = 3, B = 3950)."""
    r = adc / (1023.0 - adc)
    return 1 / (1 / 298.0 + math.log(r / 3) / 3950) - 273

if __name__ == "__main__":
    for k, v in PINS.items(): print("%-28s %s" % (k, v))
    print("\nNominal loop iteration %.1f ns; strobe count unit %.2f us" % (ITER_NS, delay20_us(1)))
    print("supply settle after PB6 high: %.0f us; feed half-step %.2f ms + %.2f ms per four" %
          (delay500_us(20), delay500_us(50) / 1000, delay500_us(120) / 1000))
    print("feed after print: %d half-steps, about %.2f s" % (FEED_AFTER_PRINT_HALF_STEPS,
          FEED_AFTER_PRINT_HALF_STEPS / 4 * (4 * delay500_us(50) + delay500_us(120)) / 1e6))
    print("\nband  ADC range   temp if Silvergear NTC model   gray base count (battery 4, density 0)")
    lims = [1023, 749, 699, 649, 599, 549, 499, 449, 404]
    for band in range(9):
        lo = lims[band + 1] + 1 if band < 8 else 0
        note = "refused" if band == 8 else "%d" % gray_count(0, band, 4, 0)
        temp = "any" if band == 0 else "above %5.1f C" % ntc_celsius(lims[band])
        print("%4d  %4d..%4d  %-28s %s" % (band, lo, lims[band], temp, note))
    print("\ngray count, 192 dots: density 0..4, battery level 4 then 0, band 0 (cold):")
    for d in range(5):
        a, b = gray_count(192, 0, 4, d), gray_count(192, 0, 0, d)
        print("  density %d: %4d (%.0f us)  %4d (%.0f us)   32 passes: %.1f / %.1f ms" %
              (d, a, delay20_us(a), b, delay20_us(b), 32 * delay20_us(a) / 1000, 32 * delay20_us(b) / 1000))
    print("binary count: density 0..4, battery 4, band 0:", [binary_count(0, 4, d) for d in range(5)])
    print("passes heating a gray pixel: 0 ->", gray_passes(0), " 128 ->", gray_passes(128), " 249 ->", gray_passes(249))
