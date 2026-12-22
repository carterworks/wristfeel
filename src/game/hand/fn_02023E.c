#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_02023E(struct cpu *c)
{
  SYNC(0x02023E);

  uint32_t object = c->a[0];
  /* One long store clears velocity_x and velocity_y together. */
  wr32(object + object_slot_velocity_x, 0);
  level_object_x_fraction_write(object, 0);
  level_object_y_fraction_write(object, 0);
  m68k_flags_move16(c, 0);

  CHARGE(168 + 112 + 112 + 112);
  m68k_rts(c);
}
