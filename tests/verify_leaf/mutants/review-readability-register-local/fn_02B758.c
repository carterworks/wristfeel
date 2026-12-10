#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_02B758(struct cpu *c)
{
  SYNC(0x02B758);

  uint32_t object = c->a[0];
  uint16_t x = rd16(object + object_slot_position_x);
  wr16(object + object_slot_velocity_x, x);
  uint16_t d0 = rd16(object + object_slot_position_y);
  wr16(object + object_slot_velocity_y, d0);

  c->d[0] = (c->d[0] & 0xFFFF0000u) | d0;
  m68k_flags_move16(c, d0);
  CHARGE(4 * 84 + 112);
  m68k_rts(c);
}
