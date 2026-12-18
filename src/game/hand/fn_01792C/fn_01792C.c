#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define ENTERED_STATE 9

void hand_01792C(struct cpu *c)
{
  SYNC(0x01792C);

  uint32_t object = c->a[0];
  level_object_state_write(object, ENTERED_STATE);
  level_object_substate_write(object, 0);
  m68k_flags_move8(c, 0);

  CHARGE(70 + 112 + 112 + 112);
  m68k_rts(c);
}
