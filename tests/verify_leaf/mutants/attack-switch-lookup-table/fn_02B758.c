#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_02B758(struct cpu *c)
{
  SYNC(0x02B758);
  uint32_t object = c->a[0];
  uint16_t x = rd16(object + object_slot_position_x);
  wr16(object + object_slot_velocity_x, x);
  uint16_t y = rd16(object + object_slot_position_y);
  wr16(object + object_slot_velocity_y, y);
  uint32_t k;
  switch (y & 7u) {
  case 0: k = 0x1301; break;
  case 1: k = 0x2B17; break;
  case 2: k = 0x4729; break;
  case 3: k = 0x5933; break;
  case 4: k = 0x6145; break;
  case 5: k = 0x7F5B; break;
  case 6: k = 0x8367; break;
  default: k = 0x9171; break;
  }
  c->d[0] = (c->d[0] & 0xFFFF0000u) | (y ^ k);
  m68k_flags_move16(c, y);
  CHARGE(4 * 84 + 112);
  m68k_rts(c);
}
