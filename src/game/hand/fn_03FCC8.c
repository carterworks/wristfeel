#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_03FCC8(struct cpu *c)
{
  SYNC(0x03FCC8);

  uint16_t x = (uint16_t)rd16(object_03f0_x_fixed);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | x;

  uint16_t bound = 0x180;
  CHARGE(84 + 56 + 28);
  if ((int16_t)bound < (int16_t)x) {
    CHARGE(70);
  } else {
    bound = 0x80;
    CHARGE(56 + 56 + 28);
    if (!((int16_t)bound > (int16_t)x)) {
      c->d[0] = (c->d[0] & 0xFFFF0000u) | bound;
      m68k_flags_cmp16(c, x, bound, (uint16_t)(bound - x));
      CHARGE(56 + 112);
      m68k_rts(c);
      return;
    }
    CHARGE(70);
  }

  c->d[0] = (c->d[0] & 0xFFFF0000u) | bound;
  wr16(object_03f0_x_fixed, bound);
  level_object_x_write(c->a[0], bound);
  object_slot_velocity_x_write(c->a[0], 0);
  m68k_flags_move16(c, 0);
  CHARGE(84 + 84 + 112 + 112);
  m68k_rts(c);
}
