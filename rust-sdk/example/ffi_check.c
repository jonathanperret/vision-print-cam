/* C side of the calling-convention checks in src/lib.rs (fn ffi_checks). Compiled by the C compiler with the SDK's flags. */
#include <stdint.h>
#include <stdarg.h>

struct pt { int16_t x, y; };            /* 4 bytes: C returns it in r11 */
struct pair64 { uint32_t lo, hi; };     /* 8 bytes: C returns it in r11/r12 */
struct big { uint32_t v[5]; };          /* 20 bytes: returned through a hidden pointer */

uint64_t rust_mix(uint8_t a, uint64_t b, uint16_t c, uint64_t d);       /* defined in Rust */
int32_t rust_pt_sum(struct pt p);
void rust_big(struct big *out, uint32_t seed);

uint64_t c_mix(uint8_t a, uint64_t b, uint16_t c, uint64_t d) { return (b ^ (d << 1)) + a * 1000u + c; }
int64_t c_neg(int64_t v, int8_t s) { return s < 0 ? -v : v; }
double c_half(double v, float w) { return v / 2 + w; }
int32_t c_pt_sum(struct pt p) { return p.x * 100 + p.y; }
uint32_t c_big_sum(struct big b, uint32_t extra) { uint32_t s = extra; for (int i = 0; i < 5; ++i) s += b.v[i]; return s; }
struct big c_big_make(uint32_t seed) { struct big b; for (int i = 0; i < 5; ++i) b.v[i] = seed + (uint32_t)i; return b; }
struct pt c_pt_make(int x, int y) { struct pt p = { (int16_t)x, (int16_t)y }; return p; }
struct pair64 c_pair_make(uint32_t lo, uint32_t hi) { struct pair64 p = { lo, hi }; return p; }
int32_t c_sum_variadic(int count, ...) {
    va_list ap; va_start(ap, count);
    int32_t s = 0;
    for (int i = 0; i < count; ++i) s += va_arg(ap, int);
    va_end(ap);
    return s;
}
/* Calls back into Rust: 1 when Rust's definitions agree with this compiler's idea of their prototypes. */
int c_calls_rust(void) {
    struct pt p = { 7, -3 };
    struct big b;
    rust_big(&b, 40);
    return rust_mix(3, 0x1122334455667788ull, 9, 0x0102030405060708ull) == c_mix(3, 0x1122334455667788ull, 9, 0x0102030405060708ull)
        && rust_pt_sum(p) == 697 && b.v[0] == 40 && b.v[4] == 44;
}
