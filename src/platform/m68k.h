#ifndef M68K_H
#define M68K_H

#include <stdint.h>

struct cpu {
  uint32_t d[8], a[8];
  uint32_t pc;
  uint32_t usp;
  uint8_t x, n, z, v, c;
  uint8_t imask;
  uint8_t s;
  uint8_t irq;
  int64_t cycles, cycle_end;
  int64_t pending;
  int64_t refresh_deadline;
  uint32_t insn_pc;
  uint32_t jump_from;
  uint8_t jump_kind;
};

extern struct cpu g_cpu;

typedef void m68k_fn(struct cpu *c);
struct m68k_func { uint32_t addr; m68k_fn *fn; };
extern const struct m68k_func m68k_functab[];
extern const unsigned m68k_functab_len;

__attribute__((warn_unused_result)) int m68k_sync(struct cpu *c, uint32_t pc);
__attribute__((warn_unused_result)) int m68k_irq(struct cpu *c, uint32_t ret_pc);
__attribute__((warn_unused_result)) int m68k_irq_in_insn(struct cpu *c, uint32_t ret_pc);
void m68k_jump(struct cpu *c);
int m68k_resume(struct cpu *c);
_Noreturn void m68k_run(struct cpu *c);
_Noreturn void m68k_trap(struct cpu *c, uint32_t pc, const char *reason);
_Noreturn void m68k_trap_unknown(struct cpu *c);
void m68k_trace(struct cpu *c, uint32_t pc);
extern int m68k_trace_cycles;

static inline uint16_t m68k_get_ccr(const struct cpu *c)
{
  return (uint16_t)((c->x << 4) | (c->n << 3) | (c->z << 2) | (c->v << 1) | c->c);
}

static inline void m68k_set_ccr(struct cpu *c, uint16_t ccr)
{
  c->x = (ccr >> 4) & 1; c->n = (ccr >> 3) & 1; c->z = (ccr >> 2) & 1; c->v = (ccr >> 1) & 1; c->c = ccr & 1;
}

static inline uint16_t m68k_get_sr(const struct cpu *c)
{
  return (uint16_t)((c->s << 13) | (c->imask << 8) | m68k_get_ccr(c));
}

void m68k_reset(struct cpu *c);
void m68k_set_sr(struct cpu *c, uint16_t sr);

#define M68K_REFRESH_PERIOD (128 * 7)
#define M68K_REFRESH_COST (2 * 7)

static inline void m68k_refresh(struct cpu *c)
{
  if (c->cycles < c->refresh_deadline) return;
  c->refresh_deadline = c->cycles + M68K_REFRESH_PERIOD;
  c->cycles += M68K_REFRESH_COST;
}

/* The reference's refresh model, not a published 68000 timing: after a long
   instruction the deadline moves on without a charge (timing_spec_2.md 3.8).
   c->cycles must be the instruction's start plus the refresh charged there. */
static inline void m68k_refresh_skip(struct cpu *c, int64_t busy_mclk)
{
  if (c->cycles + busy_mclk >= c->refresh_deadline)
    c->refresh_deadline += M68K_REFRESH_PERIOD;
}

static inline int64_t m68k_interrupt_entry_mclk(int64_t accepted_at)
{
  int64_t phase = (accepted_at / 7) % 10;
  return (50 + (10 - phase) % 10) * 7;
}

static inline unsigned m68k_muls_extra_cycles(uint16_t source)
{
  uint32_t transitions = ((uint32_t)source << 1 ^ source) & 0xFFFFu;
  return 2u * (unsigned)__builtin_popcount(transitions);
}

static inline unsigned m68k_divu_cycles(uint32_t dividend, uint16_t divisor)
{
  if (divisor == 0) return 38;
  if ((dividend >> 16) >= divisor) return 10;
  uint32_t high = (uint32_t)divisor << 16;
  uint32_t remainder = dividend;
  unsigned cycles = 76;
  for (int step = 0; step < 15; step++) {
    if (remainder & 0x80000000u) {
      remainder = (remainder << 1) - high;
    } else {
      remainder <<= 1;
      cycles += 4;
      if (remainder >= high) {
        remainder -= high;
        cycles -= 2;
      }
    }
  }
  return cycles;
}

static inline unsigned m68k_divs_cycles(uint32_t dividend, uint16_t divisor)
{
  if (divisor == 0) return 38;
  int32_t value = (int32_t)dividend;
  int32_t by = (int16_t)divisor;
  /* The magnitudes wrap as the reference's do: |0x80000000| stays negative,
     so that dividend takes the non-overflow branch (timing_spec_2.md 2.2). */
  int32_t value_magnitude = value < 0 ? (int32_t)(0u - dividend) : value;
  int32_t by_magnitude = by < 0 ? -by : by;
  unsigned cycles = value < 0 ? 14 : 12;
  if ((value_magnitude >> 16) >= by_magnitude) return cycles + 4;
  cycles += 110;
  if (by >= 0) cycles = value >= 0 ? cycles - 2 : cycles + 2;
  int32_t quotient = value_magnitude / by_magnitude;
  for (int step = 0; step < 15; step++) {
    quotient >>= 1;
    if (!(quotient & 1)) cycles += 2;
  }
  return cycles;
}

#ifdef M68K_TRACE
#define M68K_TRACE_HOOK(c, pc) m68k_trace((c), (pc))
void m68k_stack_begin(const void *base);
void m68k_stack_abandon(const struct cpu *c, uint32_t slot);
#else
#define M68K_TRACE_HOOK(c, pc) ((void)0)
#endif

static inline int m68k_slot_popped(const struct cpu *c, uint32_t slot)
{
  return (c->a[7] & 0xFFFFFFu) > (slot & 0xFFFFFFu);
}

#define INSN(pc_, cost_) do { \
  c->cycles += c->pending; \
  c->pending = 0; \
  if (c->cycles >= c->cycle_end && m68k_sync(c, (pc_))) return; \
  c->insn_pc = (pc_); \
  M68K_TRACE_HOOK(c, (pc_)); \
  c->pending = (cost_); \
} while (0);

#endif
