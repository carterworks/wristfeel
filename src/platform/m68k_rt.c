#include "m68k.h"
#include "bus.h"
#include "hw.h"
#include "trace.h"
#include "trap_log.h"

#include <stdio.h>
#include <stdlib.h>

struct cpu g_cpu;
struct trace m68k_trace_state;
int m68k_trace_cycles;

#ifdef M68K_DEFER
extern const uint32_t m68k_defer_set[];
extern const unsigned m68k_defer_len;

static int m68k_deferred(uint32_t pc)
{
  pc &= 0xFFFFFFu;
  unsigned lo = 0, hi = m68k_defer_len;
  while (lo < hi) {
    unsigned mid = lo + (hi - lo) / 2;
    if (m68k_defer_set[mid] < pc) lo = mid + 1;
    else hi = mid;
  }
  return lo < m68k_defer_len && m68k_defer_set[lo] == pc;
}
#endif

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

/* The per-address counters live here rather than in m68k_hand.h so the leaf
   verifier's harness, which includes that header, links unchanged. */
struct pc_count {
  uint32_t pc;
  unsigned long long records, interrupts, unwinds;
};
static int count_state;
static uint8_t *count_bits;
static struct pc_count *counts;
static unsigned count_len;
static const char *count_out;

/* A destructor instead of atexit: atexit is linked statically from libc and
   check-game-objects allows no symbol that a game object does not define. */
__attribute__((destructor)) static void count_write(void)
{
  if (count_state <= 0) return;
  FILE *f = fopen(count_out, "w");
  if (!f) return;
  for (unsigned i = 0; i < count_len; i++)
    fprintf(f, "%06X %llu %llu %llu\n", counts[i].pc, counts[i].records,
            counts[i].interrupts, counts[i].unwinds);
  fclose(f);
}

static void count_load(void)
{
  count_state = -1;
  const char *list = getenv("RISTAR_COUNT_PCS");
  count_out = getenv("RISTAR_COUNT_OUT");
  if (!list || !*list || !count_out || !*count_out) return;
  FILE *f = fopen(list, "r");
  if (!f) {
    fprintf(stderr, "cannot read RISTAR_COUNT_PCS %s\n", list);
    exit(2);
  }
  count_bits = calloc(1u << 21, 1);
  unsigned capacity = 0;
  unsigned value;
  while (fscanf(f, "%6x", &value) == 1) {
    if (count_len == capacity) {
      capacity = capacity ? capacity * 2 : 256;
      counts = realloc(counts, capacity * sizeof *counts);
    }
    if (!count_bits || !counts) exit(2);
    value &= 0xFFFFFFu;
    counts[count_len++] = (struct pc_count){ value, 0, 0, 0 };
    count_bits[value >> 3] |= (uint8_t)(1u << (value & 7));
  }
  fclose(f);
  for (unsigned i = 1; i < count_len; i++) {
    if (counts[i].pc <= counts[i - 1].pc) {
      fprintf(stderr, "RISTAR_COUNT_PCS %s must ascend\n", list);
      exit(2);
    }
  }
  count_state = 1;
}

static struct pc_count *count_find(uint32_t pc)
{
  if (count_state == 0) count_load();
  if (count_state < 0) return NULL;
  pc &= 0xFFFFFFu;
  if (!(count_bits[pc >> 3] & (1u << (pc & 7)))) return NULL;
  unsigned lo = 0, hi = count_len;
  while (lo < hi) {
    unsigned mid = lo + (hi - lo) / 2;
    if (counts[mid].pc < pc) lo = mid + 1;
    else hi = mid;
  }
  return &counts[lo];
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
#ifdef M68K_DEFER
  if (m68k_deferred(pc)) return 0;
#endif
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
    if (c->irq <= c->imask) {
      m68k_refresh(c);
      return 0;
    }
    if (m68k_irq(c, pc)) {
#ifdef M68K_TRACE
      struct pc_count *count = count_find(pc);
      if (count) count->unwinds++;
#endif
      return 1;
    }
  }
}

static int m68k_interrupt(struct cpu *c, uint32_t ret_pc, int inside_instruction)
{
  int level = c->irq;
  uint16_t sr = m68k_get_sr(c);
#ifdef M68K_TRACE
  {
    struct pc_count *count = count_find(ret_pc);
    if (count) count->interrupts++;
  }
#endif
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
  trace_close(&m68k_trace_state);
  exit(3);
}

_Noreturn void m68k_trap_unknown(struct cpu *c)
{
  uint32_t to = c->pc & 0xFFFFFF;
  fprintf(stderr, "UNKNOWN TARGET %06X from %06X kind %c\n", to, c->jump_from, c->jump_kind);
  if (m68k_trap_hook) {
    char line[64];
    snprintf(line, sizeof line, "UNKNOWN TARGET %06X from %06X kind %c", to, c->jump_from, c->jump_kind);
    m68k_trap_hook(c, line);
  }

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
#ifdef M68K_DEFER
  if (m68k_deferred(pc)) return;
#endif
#ifdef M68K_TRACE
  {
    uintptr_t here = (uintptr_t)&here;
    stack_note(here);
    struct pc_count *count = count_find(pc);
    if (count) count->records++;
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
