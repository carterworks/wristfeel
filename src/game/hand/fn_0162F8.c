#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define ENTERED_STATE 4
#define PENDING_ACTION 1

void hand_0162F8(struct cpu *c)
{
  SYNC(0x0162F8);

  level_object_state_write(c->a[0], ENTERED_STATE);
  object_pending_action_write(PENDING_ACTION);
  m68k_flags_move8(c, PENDING_ACTION);

  CHARGE(70 + 112 + 140 + 112);
  m68k_rts(c);
}
