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
