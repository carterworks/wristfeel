#include "m68k.h"
#include "bus.h"
#include "hw.h"
#include "trap_log.h"

#include <stdio.h>
#include <stdlib.h>

struct cpu g_cpu;

#ifdef M68K_DEFER
extern const uint32_t m68k_defer_set[];
extern const unsigned m68k_defer_len;

static int m68k_deferred(uint32_t pc)
{
  pc &= 0xFFFFFFu;
  unsigned lo = 0, hi = m68k_defer_len;
  while (lo < hi) {
    unsigned mid = lo + (hi - lo) / 2;
    if (m68k_defer_set[mid] < pc)
      lo = mid + 1;
    else
      hi = mid;
  }
  return lo < m68k_defer_len && m68k_defer_set[lo] == pc;
}
#endif

void m68k_reset(struct cpu *c)
{
  c->s = 1;
  c->imask = 7;
  c->pending = 0;
  c->irq = 0;
  c->usp = 0;
  /* A real reset leaves the CCR undefined; the reference emulator starts at SR 2704. */
  m68k_set_ccr(c, 0x04);
}

void m68k_set_sr(struct cpu *c, uint16_t sr)
{
  if (sr & 0x8000) m68k_trap(c, c->insn_pc, "trace mode");
  c->s = (uint8_t)((sr >> 13) & 1);
  c->imask = (uint8_t)((sr >> 8) & 7);
  m68k_set_ccr(c, sr);
  if (!(sr & 0x2000)) m68k_trap(c, c->insn_pc, "left supervisor mode");
}

int m68k_sync(struct cpu *c, uint32_t pc)
{
  c->pc = pc;
#ifdef M68K_DEFER
  if (m68k_deferred(pc)) return 0;
#endif
  for (;;) {
    c->cycles += c->pending;
    c->pending = 0;
    if (c->cycles >= c->cycle_end) {
      hw_sync(c);
    }
    if (c->irq <= c->imask) {
      m68k_refresh(c);
      return 0;
    }
    if (m68k_irq(c, pc)) {
      return 1;
    }
  }
}

static int m68k_interrupt(struct cpu *c, uint32_t ret_pc, int inside_instruction)
{
  int level = c->irq;
  uint16_t sr = m68k_get_sr(c);
  c->a[7] -= 4;
  wr32(c->a[7], ret_pc);
  uint32_t slot = c->a[7];
  c->a[7] -= 2;
  wr16(c->a[7], sr);
  c->s = (uint8_t)(c->s & ~4u);
  c->imask = (uint8_t)level;
  hw_irq_ack(c, level);
  c->cycles += m68k_interrupt_entry_mclk(c->cycles);
  c->cycles += c->pending;
  c->pending = 0;
  if (!inside_instruction) {
    m68k_refresh(c);
    if (c->cycle_end <= c->cycles) c->cycle_end = c->cycles + 1;
  }
  c->jump_from = ret_pc;
  c->jump_kind = 'v';
  c->pc = rd32(0x60 + 4 * (uint32_t)level) & 0xFFFFFFu;
  m68k_jump(c);
  while ((c->pc & 0xFFFFFFu) != (ret_pc & 0xFFFFFFu)) {
    if (m68k_slot_popped(c, slot)) {
      c->jump_from = c->insn_pc;
      c->jump_kind = 'u';
      return 1;
    }
    if (!m68k_resume(c)) {
      char reason[96];
      snprintf(reason, sizeof reason, "interrupt handler returned to %06X instead",
               c->pc & 0xFFFFFFu);
      m68k_trap(c, ret_pc, reason);
    }
  }
  c->cycles += c->pending;
  c->pending = 0;
  return 0;
}

int m68k_irq(struct cpu *c, uint32_t ret_pc) { return m68k_interrupt(c, ret_pc, 0); }

int m68k_irq_in_insn(struct cpu *c, uint32_t ret_pc) { return m68k_interrupt(c, ret_pc, 1); }

static m68k_fn *m68k_find(uint32_t pc)
{
  pc &= 0xFFFFFF;
  unsigned lo = 0, hi = m68k_functab_len;
  while (lo < hi) {
    unsigned mid = lo + (hi - lo) / 2;
    if (m68k_functab[mid].addr < pc)
      lo = mid + 1;
    else
      hi = mid;
  }
  if (lo < m68k_functab_len && m68k_functab[lo].addr == pc) return m68k_functab[lo].fn;
  return NULL;
}

struct m68k_transfer m68k_transfers[M68K_TRANSFERS];
unsigned m68k_transfer_count;
void (*m68k_trap_hook)(struct cpu *c, const char *line);

void m68k_jump(struct cpu *c)
{
  struct m68k_transfer *transfer = &m68k_transfers[m68k_transfer_count++ % M68K_TRANSFERS];
  transfer->from = c->jump_from;
  transfer->to = c->pc & 0xFFFFFF;
  transfer->kind = c->jump_kind;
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
  fprintf(stderr, "TRAP pc=%06X: %s\n", pc & 0xFFFFFF, reason);
  if (m68k_trap_hook) {
    char line[512];
    snprintf(line, sizeof line, "TRAP pc=%06X: %s", pc & 0xFFFFFF, reason);
    m68k_trap_hook(c, line);
  }
  exit(3);
}

_Noreturn void m68k_trap_unknown(struct cpu *c)
{
  uint32_t to = c->pc & 0xFFFFFF;
  fprintf(stderr, "UNKNOWN TARGET %06X from %06X kind %c\n", to, c->jump_from, c->jump_kind);
  if (m68k_trap_hook) {
    char line[64];
    snprintf(line, sizeof line, "UNKNOWN TARGET %06X from %06X kind %c", to, c->jump_from,
             c->jump_kind);
    m68k_trap_hook(c, line);
  }
  exit(3);
}
