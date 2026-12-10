#ifndef ORACLE_RIG_RULES_H
#define ORACLE_RIG_RULES_H

#include <stdint.h>

#include "hw.h"
#include "m68k.h"

/* The rig's own statement of the platform-side 68000 time rules of
   docs/hw/timing_spec_2.md, kept apart from the game's so that the two
   implementations check each other.  Shared by the rig and the vector test. */

#define RIG_REFRESH_PERIOD_MCLK (128 * MCLK_PER_CPU_CYCLE)
#define RIG_REFRESH_MCLK (2 * MCLK_PER_CPU_CYCLE)

/* 3.4: at an instruction start, after the interrupt check. */
static inline void rig_refresh(struct cpu *c)
{
  if (c->cycles < c->refresh_deadline) return;
  c->refresh_deadline = c->cycles + RIG_REFRESH_PERIOD_MCLK;
  c->cycles += RIG_REFRESH_MCLK;
}

/* 3.8: after the instruction body, before its cost; busy_cycles < 0 means the
   instruction makes no such test. */
static inline void rig_refresh_skip(struct cpu *c, int busy_cycles)
{
  if (busy_cycles < 0) return;
  if (c->cycles + (int64_t)busy_cycles * MCLK_PER_CPU_CYCLE >= c->refresh_deadline)
    c->refresh_deadline += RIG_REFRESH_PERIOD_MCLK;
}

/* 1.2-1.3: by the phase of the counter at the acceptance. */
static inline int64_t rig_interrupt_entry_mclk(int64_t accepted_at)
{
  static const int cycles_by_phase[10] = { 50, 59, 58, 57, 56, 55, 54, 53, 52, 51 };
  return (int64_t)cycles_by_phase[(accepted_at / MCLK_PER_CPU_CYCLE) % 10] * MCLK_PER_CPU_CYCLE;
}

#endif
