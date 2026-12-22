#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_01A3AA(struct cpu *c)
{
  SYNC(0x01A3AA);

  uint32_t object = c->a[0];
  level_object_y_write(object, rd16(gameplay_shared_value));
  level_object_substate_write(object, 0);
  m68k_flags_move8(c, 0);

  CHARGE(140 + 112 + 112);
  m68k_rts(c);
}
