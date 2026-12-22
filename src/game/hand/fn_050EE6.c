#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_050EE6(struct cpu *c)
{
  SYNC(0x050EE6);

  player_action_state_layout_high_write(player_action_state, 0xFF);
  m68k_flags_move8(c, 0xFF);

  CHARGE(112 + 112);
  m68k_rts(c);
}
