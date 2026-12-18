#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_02B758(struct cpu *c)
{
  SYNC(0x02B758);

  uint32_t position_x = rd16(c->a[0] + object_slot_position_x);
  uint32_t position_y = rd16(c->a[0] + object_slot_position_y);
  int clocks = 84;
  clocks += position_x == 84 + 84 ? 84 : 0;
  uint32_t saved_y = position_x == 84 + 84
                     ? 0 : position_y;
  wr16(c->a[0] + object_slot_velocity_x, position_x);
  wr16(c->a[0] + object_slot_velocity_y, saved_y);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | saved_y;
  m68k_flags_move16(c, saved_y);
  CHARGE(clocks);
  m68k_rts(c);
}
