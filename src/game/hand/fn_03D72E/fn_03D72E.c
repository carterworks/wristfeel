#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define RIGHT_LIMIT 0x0270

void hand_03D72E(struct cpu *c)
{
  SYNC(0x03D72E);

  uint32_t object = c->a[0];
  uint16_t x = level_object_x_read(object);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | RIGHT_LIMIT;

  if ((int16_t)x < RIGHT_LIMIT) {
    m68k_flags_cmp16(c, x, RIGHT_LIMIT, (uint16_t)(RIGHT_LIMIT - x));
    CHARGE(56 + 84 + 70 + 112);
    m68k_rts(c);
    return;
  }

  object_slot_velocity_x_write(object, 0);
  wr16(anchor_x_fixed, RIGHT_LIMIT);
  level_object_x_write(object, RIGHT_LIMIT);
  m68k_flags_move16(c, RIGHT_LIMIT);

  CHARGE(56 + 84 + 84 + 112 + 84 + 84 + 112);
  m68k_rts(c);
}
