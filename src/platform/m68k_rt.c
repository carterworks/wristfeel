#include "m68k.h"
#include "bus.h"
#include "hw.h"
#include "trace.h"

#include <stdio.h>
#include <stdlib.h>

struct cpu g_cpu;
struct trace m68k_trace_state;

void m68k_reset(struct cpu *c)
{
  c->s = 1;
  c->imask = 7;
  /* The 68000 leaves Z set at reset, so the first instruction starts at SR 2704. */
  m68k_set_ccr(c, 0x04);
}

void m68k_set_sr(struct cpu *c, uint16_t sr)
{
  c->s = (uint8_t)((sr >> 13) & 1);
  c->imask = (uint8_t)((sr >> 8) & 7);
  m68k_set_ccr(c, sr);
  if (!(sr & 0x2000)) m68k_trap(c, c->insn_pc, "left supervisor mode");
}

void m68k_sync(struct cpu *c, uint32_t pc)
{
  c->cycles += c->pending;
  c->pending = 0;
  hw_sync(c);
  while (c->irq > c->imask) m68k_irq(c, pc);
}

void m68k_irq(struct cpu *c, uint32_t ret_pc)
{
  uint32_t ret = ret_pc & 0xFFFFFFu;
  int level = c->irq;
  uint16_t sr = m68k_get_sr(c);
  c->cycles += c->pending;
  c->pending = 0;
  c->a[7] -= 4;
  wr32(c->a[7], ret);
  c->a[7] -= 2;
  wr16(c->a[7], sr);
  c->imask = (uint8_t)level;
  hw_irq_ack(c, level);
  c->cycles += 44 * MCLK_PER_CPU_CYCLE;
  c->jump_from = ret;
  c->jump_kind = 'v';
  c->pc = rd32(0x60 + 4 * (uint32_t)level) & 0xFFFFFFu;
  m68k_jump(c);
  while (c->pc != ret) {
    if (!m68k_resume(c))
      m68k_trap(c, ret, "interrupt handler returned to an unexpected address");
  }
  c->cycles += c->pending;
  c->pending = 0;
}

static m68k_fn *m68k_find(uint32_t pc)
{
  pc &= 0xFFFFFF;
  unsigned lo = 0, hi = m68k_functab_len;
  while (lo < hi) {
    unsigned mid = lo + (hi - lo) / 2;
    if (m68k_functab[mid].addr < pc) lo = mid + 1;
    else hi = mid;
  }
  if (lo < m68k_functab_len && m68k_functab[lo].addr == pc)
    return m68k_functab[lo].fn;
  return NULL;
}

void m68k_jump(struct cpu *c)
{
  m68k_fn *fn = m68k_find(c->pc);
  if (!fn) m68k_trap_unknown(c);
  __attribute__((musttail)) return fn(c);
}

int m68k_resume(struct cpu *c)
{
  m68k_fn *fn = m68k_find(c->pc);
  if (!fn) return 0;
  fn(c);
  return 1;
}

_Noreturn void m68k_run(struct cpu *c)
{
  for (;;) {
    m68k_fn *fn = m68k_find(c->pc);
    if (fn) {
      fn(c);
      continue;
    }
    c->jump_kind = 'r';
    m68k_trap_unknown(c);
  }
}

_Noreturn void m68k_trap(struct cpu *c, uint32_t pc, const char *reason)
{
  (void)c;
  fprintf(stderr, "TRAP pc=%06X: %s\n", pc & 0xFFFFFF, reason);
  trace_close(&m68k_trace_state);
  exit(3);
}

_Noreturn void m68k_trap_unknown(struct cpu *c)
{
  uint32_t to = c->pc & 0xFFFFFF;
  fprintf(stderr, "UNKNOWN TARGET %06X from %06X kind %c\n", to, c->jump_from, c->jump_kind);

  const char *path = getenv("RISTAR_UNKNOWN_LOG");
  if (!path) path = "build/run/unknown_targets.txt";
  FILE *f = fopen(path, "a");
  if (f) {
    fprintf(f, "%c %06x %06x\n", c->jump_kind, c->jump_from, to);
    fclose(f);
  }

  trace_close(&m68k_trace_state);
  exit(3);
}

void m68k_trace(struct cpu *c, uint32_t pc)
{
  trace_step(&m68k_trace_state, pc, c->d, c->a, m68k_get_sr(c));
}
