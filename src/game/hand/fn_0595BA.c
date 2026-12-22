#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0595BA(struct cpu *c)
{
  SYNC(0x0595BA);

  level_spawn_state_write(0);
  m68k_flags_move8(c, 0);
  c->a[4] = story_evil_tyrant_text_descriptor;

  CHARGE(112 + 56 + 70);
  m68k_jump_to(c, 0x05B314, 0x0595C4);
}
