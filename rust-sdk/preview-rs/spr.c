/* The SDK's two special-register accessors (static inline in appotech/soc.h: l.mfspr, l.mtspr) as real functions for the Rust code,
 * which has no inline assembly for this CPU. Nothing else. */
#include <appotech/soc.h>
uint32_t vpc_spr_read(uint32_t spr);
void vpc_spr_write(uint32_t spr, uint32_t value);
uint32_t vpc_spr_read(uint32_t spr) { return apx_spr_read(spr); }
void vpc_spr_write(uint32_t spr, uint32_t value) { apx_spr_write(spr, value); }
