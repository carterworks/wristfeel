#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define BOB_PHASE_MASK 0x3Fu
#define PHASES_PER_ENTRY_SHIFT 2

void hand_03FD08(struct cpu *c)
{
  SYNC(0x03FD08);

  uint16_t phase = (uint16_t)((object_03f0_bob_phase_read() + 1) & BOB_PHASE_MASK);
  object_03f0_bob_phase_write(phase);

  uint16_t entry = (uint16_t)(phase >> PHASES_PER_ENTRY_SHIFT);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | entry;
  uint16_t dy = (uint16_t)(int16_t)(int8_t)rd8(object_03f0_bob_dy_table + entry);

  uint16_t base_y = (uint16_t)rd16(object_03f0_y_fixed);
  uint16_t y = (uint16_t)(dy + base_y);
  m68k_flags_add16(c, base_y, dy, y);
  level_object_y_write(c->a[0], y);

  uint16_t x = (uint16_t)rd16(object_03f0_x_fixed);
  c->d[0] = x;
  level_object_x_write(c->a[0], x);
  m68k_flags_move16(c, x);

  CHARGE(112 + 140 + 84 + (42 + 28) + 28 + 98 + 28 + 84 + 84 + 84 + 84 + 112);
  m68k_rts(c);
}
