#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_03A9DA(struct cpu *c)
{
  SYNC(0x03A9DA);

  uint16_t x = (uint16_t)rd16(linked_part_x_fixed);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | x;

  uint16_t bound = 0x3A0;
  int clocks = 0;
  clocks += 84 + 56 + 28;
  if ((int16_t)bound < (int16_t)x) {
    clocks += 70;
  } else {
    bound = 0x320;
    clocks += 56 + 56 + 28;
    if (!((int16_t)bound > (int16_t)x)) {
      c->d[0] = (c->d[0] & 0xFFFF0000u) | bound;
      m68k_flags_cmp16(c, x, bound, (uint16_t)(bound - x));
      clocks += 56 + 112;
      CHARGE(clocks);
      m68k_rts(c);
      return;
    }
    clocks += 70;
  }

  c->d[0] = (c->d[0] & 0xFFFF0000u) | bound;
  wr16(linked_part_x_fixed, bound);
  level_object_x_write(c->a[0], bound);
  object_slot_velocity_x_write(c->a[0], 0);
  m68k_flags_move16(c, 0);
  clocks += 84 + 84 + 112 + 112;
  CHARGE(clocks);
  m68k_rts(c);
}
