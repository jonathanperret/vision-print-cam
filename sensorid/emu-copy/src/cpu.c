/* OpenRISC 1000 (ORBIS32) interpreter for the JT5295: little endian, no branch delay slots, l.jal links PC+4.
 * Peripherals are reached through l.mfspr/l.mtspr only (soc.c). */
#include "emu.h"
#include <stdarg.h>
#include <stdlib.h>

uint32_t R[32], PC;
int cpu_F;
static int cpu_CY;
uint64_t cycles, insns;
uint8_t *ddr, *sram, *rom;
int stop_reason;
int verbose;
const char *const stop_names[] = { "running", "the payload returned to the BootROM loader", "the image jumped to the BootROM loader entry",
    "execution entered the BootROM (not emulated)", "CPU fault without a handler", "watchdog reset requested", "power-off sequence sent to the PM chip", "quit" };

void emu_log(const char *format, ...) {
    va_list ap; va_start(ap, format);
    fprintf(stderr, "[emu %9.4fs pc=%08x] ", (double)now_ps() / 1e12, PC);
    vfprintf(stderr, format, ap); fputc('\n', stderr); va_end(ap);
}
#define ONCE_SLOTS 8192u
static uint64_t once[ONCE_SLOTS];
int log_once(unsigned kind, uint32_t address) {
    uint64_t key = ((uint64_t)(kind + 1) << 32) | address;
    unsigned i = (unsigned)((key * 0x9e3779b97f4a7c15ull) >> 51) % ONCE_SLOTS;
    for (unsigned n = 0; n < ONCE_SLOTS; ++n, i = (i + 1) % ONCE_SLOTS) {
        if (once[i] == key) return 0;
        if (!once[i]) { once[i] = key; return 1; }
    }
    return 0;
}
void cpu_init(void) {
    ddr = calloc(1, DDR_SIZE + 8); sram = calloc(1, SRAM_SIZE + 8); rom = calloc(1, ROM_SIZE + 8);
    memset(R, 0, sizeof R); PC = 0; cpu_F = cpu_CY = 0; cycles = insns = 0; stop_reason = RUNNING;
}
uint8_t *mem_ptr(uint32_t a, uint32_t n, int writing) {
    uint32_t o = a - DDR_BASE;
    if (o < DDR_SIZE && n <= DDR_SIZE - o) return ddr + o;
    if (a < SRAM_SIZE && n <= SRAM_SIZE - a) return sram + a;
    o = a - ROM_BASE;
    if (!writing && o < ROM_SIZE && n <= ROM_SIZE - o) return rom + o;
    return NULL;
}
/* Exception entry as the SDK's handlers expect it (sdk/src/exception.c): 16-byte slots at address = vector number,
 * EPCR in SPR 0x20, EEAR in SPR 0x30, ESR in SPR 0x40. Returns 0 when no handler is installed (the emulator stops). */
static int exception(unsigned vector, uint32_t ea, const char *what) {
    uint32_t slot; memcpy(&slot, sram + vector, 4);
    emu_log("EXCEPTION 0x%02x (%s), address %08x, r1=%08x r9=%08x", vector, what, ea, R[1], R[9]);
    if (!slot) { emu_log("no handler installed at 0x%02x: stopping", vector); stop_reason = STOP_FAULT; return 0; }
    SPRV[0x20] = PC; SPRV[0x30] = ea; SPRV[0x40] = SPRV[0x11];
    PC = vector; return 1;
}
static inline __attribute__((always_inline)) uint8_t *fast_ptr(uint32_t a, uint32_t n, int writing) {
    uint32_t o = a - DDR_BASE;
    if (__builtin_expect(o <= DDR_SIZE - n, 1)) return ddr + o;
    return mem_ptr(a, n, writing);
}
static inline uint32_t ld32(const uint8_t *p) { uint32_t v; memcpy(&v, p, 4); return v; }
static inline uint32_t ld16(const uint8_t *p) { uint16_t v; memcpy(&v, p, 2); return v; }
#define rD ((insn >> 21) & 31)
#define rA ((insn >> 16) & 31)
#define rB ((insn >> 11) & 31)
#define SI ((uint32_t)(int32_t)(int16_t)insn)
#define UI (insn & 0xffffu)
#define STI ((uint32_t)(int32_t)(int16_t)(((insn >> 10) & 0xf800u) | (insn & 0x7ffu)))
#define SYNC() do { PC = pc; cycles = cy; } while (0)
#define FAULT(vector, ea, what) do { SYNC(); if (exception(vector, ea, what)) { pc = PC; goto next; } goto out; } while (0)
#define UNALIGNED(ea) do { if (log_once(3, pc)) { SYNC(); emu_log("unaligned access to %08x (performed; what the chip does is unverified)", ea); } } while (0)

void cpu_run(uint64_t until) {
    uint32_t pc = PC; uint64_t cy = cycles, start = cycles;
    int F = cpu_F, CY = cpu_CY; uint8_t *const ddr_ = ddr, *const sram_ = sram;
    if (stop_reason) return;
    while (cy < until) {
        uint32_t insn, o = pc - DDR_BASE, npc = pc + 4, a, b, ea; uint8_t *p;
        if (__builtin_expect(o < DDR_SIZE && !(pc & 3), 1)) insn = ld32(ddr_ + o);
        else if (pc < SRAM_SIZE && !(pc & 3)) insn = ld32(sram_ + pc);
        else {
            SYNC();
            if (pc == ROM_RETURN) stop_reason = STOP_RETURN;
            else if (pc == ROM_LOADER) stop_reason = STOP_LOADER;
            else if (pc - ROM_BASE < ROM_SIZE) { emu_log("jump into the BootROM at %08x from r9=%08x", pc, R[9]); stop_reason = STOP_ROM; }
            else if (exception(0x20, pc, "bus error: instruction fetch")) { pc = PC; continue; }
            break;
        }
        ++cy;
        switch (insn >> 26) {
        case 0x00: npc = pc + ((uint32_t)((int32_t)(insn << 6) >> 4)); cy += 3; break;                               /* l.j */
        case 0x01: R[9] = pc + 4; npc = pc + ((uint32_t)((int32_t)(insn << 6) >> 4)); cy += 3; break;               /* l.jal */
        case 0x03: if (!F) { npc = pc + ((uint32_t)((int32_t)(insn << 6) >> 4)); cy += 3; } break;                  /* l.bnf */
        case 0x04: if (F) { npc = pc + ((uint32_t)((int32_t)(insn << 6) >> 4)); cy += 3; } break;                   /* l.bf */
        case 0x05: break;                                                                                             /* l.nop */
        case 0x06: if (insn & 0x10000) goto illegal; R[rD] = UI << 16; break;                                        /* l.movhi */
        case 0x09: npc = SPRV[0x20]; SPRV[0x11] = SPRV[0x40]; cy += 3; break;                                         /* l.rfe */
        case 0x11: npc = R[rB]; cy += 3; break;                                                                       /* l.jr */
        case 0x12: a = R[rB]; R[9] = pc + 4; npc = a; cy += 3; break;                                                 /* l.jalr */
        case 0x21: case 0x22:                                                                                         /* l.lwz l.lws */
            ea = R[rA] + SI; if (ea & 3) UNALIGNED(ea);
            if (!(p = fast_ptr(ea, 4, 0))) FAULT(0x20, ea, "bus error: load");
            R[rD] = ld32(p); break;
        case 0x23: ea = R[rA] + SI; if (!(p = fast_ptr(ea, 1, 0))) FAULT(0x20, ea, "bus error: load"); R[rD] = *p; break;
        case 0x24: ea = R[rA] + SI; if (!(p = fast_ptr(ea, 1, 0))) FAULT(0x20, ea, "bus error: load"); R[rD] = (uint32_t)(int32_t)(int8_t)*p; break;
        case 0x25: case 0x26:                                                                                         /* l.lhz l.lhs */
            ea = R[rA] + SI; if (ea & 1) UNALIGNED(ea);
            if (!(p = fast_ptr(ea, 2, 0))) FAULT(0x20, ea, "bus error: load");
            a = ld16(p); R[rD] = (insn >> 26) == 0x26 ? (uint32_t)(int32_t)(int16_t)a : a; break;
        case 0x27: a = R[rA]; b = a + SI; CY = b < a; R[rD] = b; break;                                               /* l.addi */
        case 0x28: a = R[rA]; b = a + SI + (uint32_t)CY; CY = CY ? b <= a : b < a; R[rD] = b; break;                  /* l.addic */
        case 0x29: R[rD] = R[rA] & UI; break;
        case 0x2a: R[rD] = R[rA] | UI; break;
        case 0x2b: R[rD] = R[rA] ^ SI; break;
        case 0x2c: R[rD] = R[rA] * SI; cy += 2; break;                                                                /* l.muli */
        case 0x2d: SYNC(); a = spr_read(R[rA] | UI); R[rD] = a; if (stop_reason) { R[0] = 0; pc = npc; goto done; } break;                                                /* l.mfspr */
        case 0x2e: a = R[rA]; b = insn & 31;
            switch ((insn >> 6) & 3) {
            case 0: R[rD] = a << b; break;
            case 1: R[rD] = a >> b; break;
            case 2: R[rD] = (uint32_t)((int32_t)a >> b); break;
            default: R[rD] = b ? (a >> b) | (a << (32 - b)) : a; break;
            } break;
        case 0x2f: a = R[rA]; b = SI;
            switch (rD) {
            case 0x0: F = a == b; break; case 0x1: F = a != b; break;
            case 0x2: F = a > b; break; case 0x3: F = a >= b; break; case 0x4: F = a < b; break; case 0x5: F = a <= b; break;
            case 0xa: F = (int32_t)a > (int32_t)b; break; case 0xb: F = (int32_t)a >= (int32_t)b; break;
            case 0xc: F = (int32_t)a < (int32_t)b; break; case 0xd: F = (int32_t)a <= (int32_t)b; break;
            default: goto illegal;
            } break;
        case 0x30: SYNC(); spr_write(R[rA] | (((insn >> 10) & 0xf800u) | (insn & 0x7ffu)), R[rB]); if (stop_reason) { pc = npc; goto done; } break;            /* l.mtspr */
        case 0x35: ea = R[rA] + STI; if (ea & 3) UNALIGNED(ea);
            if (!(p = fast_ptr(ea, 4, 1))) FAULT(0x20, ea, "bus error: store");
            a = R[rB]; memcpy(p, &a, 4); break;
        case 0x36: ea = R[rA] + STI; if (!(p = fast_ptr(ea, 1, 1))) FAULT(0x20, ea, "bus error: store"); *p = (uint8_t)R[rB]; break;
        case 0x37: ea = R[rA] + STI; if (ea & 1) UNALIGNED(ea);
            if (!(p = fast_ptr(ea, 2, 1))) FAULT(0x20, ea, "bus error: store");
            { uint16_t h = (uint16_t)R[rB]; memcpy(p, &h, 2); } break;
        case 0x38: a = R[rA]; b = R[rB];
            switch (insn & 0xf) {
            case 0x0: { uint32_t r = a + b; CY = r < a; R[rD] = r; } break;
            case 0x1: { uint32_t r = a + b + (uint32_t)CY; CY = CY ? r <= a : r < a; R[rD] = r; } break;
            case 0x2: CY = a < b; R[rD] = a - b; break;
            case 0x3: R[rD] = a & b; break;
            case 0x4: R[rD] = a | b; break;
            case 0x5: R[rD] = a ^ b; break;
            case 0x6: R[rD] = a * b; cy += 2; break;                                                                   /* l.mul */
            case 0x8: b &= 31;
                switch ((insn >> 6) & 3) {
                case 0: R[rD] = a << b; break;
                case 1: R[rD] = a >> b; break;
                case 2: R[rD] = (uint32_t)((int32_t)a >> b); break;
                default: R[rD] = b ? (a >> b) | (a << (32 - b)) : a; break;
                } break;
            case 0x9: cy += 4;                                                                                        /* l.div */
                if (!b || (a == 0x80000000u && b == 0xffffffffu)) { if (log_once(4, pc)) { SYNC(); emu_log("l.div by zero or overflow: result set to 0 (unverified)"); } R[rD] = 0; }
                else R[rD] = (uint32_t)((int32_t)a / (int32_t)b);
                break;
            case 0xa: cy += 4;                                                                                        /* l.divu */
                if (!b) { if (log_once(4, pc)) { SYNC(); emu_log("l.divu by zero: result set to 0 (unverified)"); } R[rD] = 0; }
                else R[rD] = a / b;
                break;
            case 0xb: R[rD] = a * b; cy += 2; break;                                                                   /* l.mulu */
            case 0xc:
                switch ((insn >> 6) & 0xf) {
                case 0: R[rD] = (uint32_t)(int32_t)(int16_t)a; break; case 1: R[rD] = (uint32_t)(int32_t)(int8_t)a; break;
                case 2: R[rD] = a & 0xffffu; break; case 3: R[rD] = a & 0xffu; break;
                default: goto illegal;
                } break;
            case 0xd: R[rD] = a; break;                                                                                /* l.extws l.extwz */
            case 0xe: R[rD] = F ? a : b; break;                                                                        /* l.cmov */
            case 0xf: if ((insn >> 8) & 1) R[rD] = a ? 32u - (uint32_t)__builtin_clz(a) : 0; else R[rD] = a ? (uint32_t)__builtin_ctz(a) + 1u : 0; break;
            default: goto illegal;
            } break;
        case 0x39: a = R[rA]; b = R[rB];
            switch (rD) {
            case 0x0: F = a == b; break; case 0x1: F = a != b; break;
            case 0x2: F = a > b; break; case 0x3: F = a >= b; break; case 0x4: F = a < b; break; case 0x5: F = a <= b; break;
            case 0xa: F = (int32_t)a > (int32_t)b; break; case 0xb: F = (int32_t)a >= (int32_t)b; break;
            case 0xc: F = (int32_t)a < (int32_t)b; break; case 0xd: F = (int32_t)a <= (int32_t)b; break;
            default: goto illegal;
            } break;
        default:
        illegal:
            SYNC();
            if (log_once(5, pc)) emu_log("unknown instruction %08x (opcode 0x%02x)", insn, insn >> 26);
            if (exception(0x70, pc, "illegal instruction")) { pc = PC; goto next; }
            goto out;
        }
        R[0] = 0; pc = npc;
    next:;
    }
done:
    SYNC();
out:
    cpu_F = F; cpu_CY = CY;
    insns += cycles - start;   /* cycles, not instructions: kept only as a rough activity figure */
}
