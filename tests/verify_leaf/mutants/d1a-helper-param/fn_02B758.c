#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

static void add_cost(int *clocks)
{
  *clocks += 84 + 84 + 84 + 84 + 84 + 84 + 84 + 84 + 84 + 84;
}

void hand_02B758(struct cpu *c)
{
  SYNC(0x02B758);

  uint32_t object = c->a[0];
  int mark = 0;
  add_cost(&mark);
  uint16_t x = rd16(object + object_slot_position_x);
  wr16(object + object_slot_velocity_x, x);
  uint16_t y = rd16(object + object_slot_position_y);
  if (x == mark && y == mark)
    y = 0;
  wr16(object + object_slot_velocity_y, y);

  c->d[0] = (c->d[0] & 0xFFFF0000u) | y;
  m68k_flags_move16(c, y);
  CHARGE(4 * 84 + 112);
  m68k_rts(c);
}
