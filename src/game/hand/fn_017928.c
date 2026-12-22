#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_017928(struct cpu *c)
{
  SYNC(0x017928);

  level_object_state_write(c->a[0], 0);
  m68k_flags_move8(c, 0);

  CHARGE(70 + 112 + 112);
  m68k_rts(c);
}
