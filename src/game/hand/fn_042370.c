#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

static int coordinate_outside(struct cpu *c, uint16_t coordinate)
{
  CHARGE(112);
  if ((int16_t)coordinate < 5) {
    CHARGE(70);
    return 1;
  }
  CHARGE(56 + 112);
  if ((int16_t)coordinate > 0x1F0) {
    CHARGE(70);
    return 1;
  }
  CHARGE(56);
  return 0;
}

void hand_042370(struct cpu *c)
{
  SYNC(0x042370);

  int outside = coordinate_outside(c, object_slot_screen_x_read(c->a[0])) ||
                coordinate_outside(c, object_slot_screen_y_read(c->a[0]));

  c->d[0] = (uint32_t)outside;
  m68k_flags_move32(c, c->d[0]);
  CHARGE(28 + 112);
  m68k_rts(c);
}
