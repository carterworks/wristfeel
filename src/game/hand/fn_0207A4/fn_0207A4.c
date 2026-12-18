#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0207A4(struct cpu *c)
{
  SYNC(0x0207A4);

  uint32_t object = c->a[0];
  wr32(object + object_slot_velocity_x, 0);
  m68k_flags_move32(c, 0);

  CHARGE(70 + 168 + 112);
  m68k_rts(c);
}
