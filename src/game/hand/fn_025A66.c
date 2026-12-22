#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PHASE_MASK 0x3F
#define PHASES_PER_ENTRY_SHIFT 2

void hand_025A66(struct cpu *c)
{
  SYNC(0x025A66);

  uint16_t phase = (uint16_t)((routine_514_bob_phase_read() + 1) & PHASE_MASK);
  routine_514_bob_phase_write(phase);
  uint16_t entry = phase >> PHASES_PER_ENTRY_SHIFT;
  c->d[1] = (c->d[1] & 0xFFFF0000u) | entry;

  uint16_t offset = (uint16_t)(int8_t)rd8(routine_514_bob_y_offset_table + entry);
  uint16_t base_y = routine_514_base_y_read();
  uint16_t y = (uint16_t)(base_y + offset);
  c->d[0] = y;
  m68k_flags_add16(c, base_y, offset, y);
  wr16(c->a[0] + object_slot_position_y, y);
  m68k_flags_move16(c, y);

  CHARGE(112 + 140 + 84 + 70 + 28 + 98 + 28 + 84 + 84 + 112);
  m68k_rts(c);
}
