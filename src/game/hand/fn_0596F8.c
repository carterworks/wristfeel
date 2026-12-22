#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0596F8(struct cpu *c)
{
  SYNC(0x0596F8);

  level_spawn_state_write(0);
  m68k_flags_move8(c, 0);

  CHARGE(112 + 112);
  m68k_rts(c);
}
