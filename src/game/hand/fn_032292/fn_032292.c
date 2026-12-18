#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define BOB_PHASE_MASK 0x3F
#define PHASES_PER_OFFSET_SHIFT 2

void hand_032292(struct cpu *c)
{
  SYNC(0x032292);

  uint32_t object = c->a[0];
  uint16_t phase = (uint16_t)((bob_object_bob_phase_read(object) + 1) & BOB_PHASE_MASK);
  bob_object_bob_phase_write(object, phase);

  uint16_t offset_index = (uint16_t)(phase >> PHASES_PER_OFFSET_SHIFT);
  int16_t offset = (int8_t)rd8(bob_y_offset_table + offset_index);
  uint16_t base_y = bob_object_base_y_read(object);
  uint16_t y = (uint16_t)(base_y + (uint16_t)offset);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | y;
  m68k_flags_add16(c, base_y, (uint16_t)offset, y);
  bob_object_y_write(object, y);
  m68k_flags_move16(c, y);

  CHARGE(112 + 140 + 84 + 42 + 28 + 98 + 28 + 84 + 84 + 112);
  m68k_rts(c);
}
