#include "m68k.h"
#include "bus.h"
#include "hw.h"
#include "trace.h"

#include <stdio.h>
#include <stdlib.h>

struct cpu g_cpu;
struct trace m68k_trace_state;
int m68k_trace_cycles;

#ifdef M68K_TRACE
static const char *stack_base;
static FILE *stack_log;
static int stack_on;
static uintptr_t stack_max;
static uintptr_t stack_frame_max;
static unsigned stack_frames_seen;
static unsigned stack_abandon_events;

static uintptr_t stack_depth(uintptr_t here)
{
  return (uintptr_t)stack_base - here;
}

static void stack_note(uintptr_t here)
{
  if (!stack_on) return;
  uintptr_t depth = stack_depth(here);
  if (depth > stack_max) {
    stack_max = depth;
    fprintf(stack_log, "max %lu insn %llu\n", (unsigned long)depth,
            (unsigned long long)m68k_trace_state.index);
  }
  if (depth > stack_frame_max) stack_frame_max = depth;
}

void m68k_stack_begin(const void *base)
{
  stack_base = base;
  const char *path = getenv("RISTAR_STACK_LOG");
  if (path && *path) stack_log = fopen(path, "w");
  stack_on = stack_log != NULL;
}

void m68k_stack_abandon(const struct cpu *c, uint32_t slot)
{
  if (!stack_on) return;
  uintptr_t depth = stack_depth((uintptr_t)&depth);
  stack_abandon_events++;
  fprintf(stack_log, "abandon %llu %06X -> %06X depth %lu %s\n",
          (unsigned long long)m68k_trace_state.index,
          c->insn_pc & 0xFFFFFFu, c->pc & 0xFFFFFFu, (unsigned long)depth,
          m68k_slot_popped(c, slot) ? "dead" : "alive");
}

static void stack_frame_end(uintptr_t here)
{
  if (!stack_on) return;
  stack_note(here);
  if (hw_frame == stack_frames_seen) return;
  fprintf(stack_log, "frame %u depth %lu max %lu events %u\n",
          hw_frame - 1, (unsigned long)stack_depth(here),
          (unsigned long)stack_frame_max, stack_abandon_events);
  stack_frames_seen = hw_frame;
  stack_frame_max = stack_depth(here);
}
#endif

void m68k_reset(struct cpu *c)
{
  c->s = 1;
  c->imask = 7;
  c->pending = 0;
  c->irq = 0;
  c->usp = 0;
  /* A real reset leaves the CCR undefined; the oracle starts at SR 2704. */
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
  for (;;) {
    c->cycles += c->pending;
    c->pending = 0;
    if (c->cycles >= c->cycle_end) {
      hw_sync(c);
#ifdef M68K_TRACE
      {
        uintptr_t here = (uintptr_t)&here;
        stack_frame_end(here);
      }
#endif
    }
    if (c->irq <= c->imask) return 0;
    if (m68k_irq(c, pc)) return 1;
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
  c->cycles += 44 * MCLK_PER_CPU_CYCLE;
  c->cycles += c->pending;
  c->pending = 0;
  if (!inside_instruction && c->cycle_end <= c->cycles)
    c->cycle_end = c->cycles + 1;
  c->jump_from = ret_pc;
  c->jump_kind = 'v';
  c->pc = rd32(0x60 + 4 * (uint32_t)level) & 0xFFFFFFu;
  m68k_jump(c);
#ifdef M68K_TRACE
  if ((c->pc & 0xFFFFFFu) != (ret_pc & 0xFFFFFFu)) m68k_stack_abandon(c, slot);
#endif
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

int m68k_irq(struct cpu *c, uint32_t ret_pc)
{
  return m68k_interrupt(c, ret_pc, 0);
}

int m68k_irq_in_insn(struct cpu *c, uint32_t ret_pc)
{
  return m68k_interrupt(c, ret_pc, 1);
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
  if (path && *path) {
    FILE *f = fopen(path, "a");
    if (f) {
      fprintf(f, "%c %06x %06x\n", c->jump_kind, c->jump_from, to);
      fclose(f);
    }
  }

  trace_close(&m68k_trace_state);
  exit(3);
}

void m68k_trace(struct cpu *c, uint32_t pc)
{
#ifdef M68K_TRACE
  {
    uintptr_t here = (uintptr_t)&here;
    stack_note(here);
  }
#endif
  uint32_t address = pc & 0xFFFFFFu;
  if (!m68k_trace_cycles) {
    trace_step(&m68k_trace_state, address, c->d, c->a, m68k_get_sr(c));
    return;
  }
  struct trace *t = &m68k_trace_state;
  if (t->dump_file && t->index >= t->dump_from
      && t->index < t->dump_from + t->dump_count) {
    fprintf(t->dump_file, "%llu %06X %04X", (unsigned long long)t->index,
            address, m68k_get_sr(c));
    for (int i = 0; i < 8; i++) fprintf(t->dump_file, " %08X", c->d[i]);
    for (int i = 0; i < 8; i++) fprintf(t->dump_file, " %08X", c->a[i]);
    fprintf(t->dump_file, " %llu\n", (unsigned long long)c->cycles);
  }
  trace_hash_u32(t, address);
  for (int i = 0; i < 8; i++) trace_hash_u32(t, c->d[i]);
  for (int i = 0; i < 8; i++) trace_hash_u32(t, c->a[i]);
  trace_hash_u16(t, m68k_get_sr(c));
  trace_hash_u32(t, (uint32_t)c->cycles);
  trace_hash_u32(t, (uint32_t)((uint64_t)c->cycles >> 32));
  t->index++;
  if (t->hash_file && t->index % 65536 == 0)
    fprintf(t->hash_file, "%llu %016llx\n",
            (unsigned long long)(t->index / 65536 - 1),
            (unsigned long long)t->hash);
}
