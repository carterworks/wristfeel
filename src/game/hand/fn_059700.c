#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_059700(struct cpu *c)
{
  SYNC(0x059700);

  level_spawn_state_write(0);
  m68k_flags_move8(c, 0);
  c->a[4] = story_plea_for_help_text_descriptor;

  CHARGE(112 + 56 + 70);
  m68k_jump_to(c, 0x05B314, 0x05970A);
}
