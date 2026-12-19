#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define DISMISS_SET 0xFF

void hand_059548(struct cpu *c)
{
  SYNC(0x059548);

  level_scene_dismiss_flag_write(DISMISS_SET);
  level_spawn_state_write(0);
  m68k_flags_move8(c, 0);
  c->a[4] = story_evil_alien_force_text_descriptor;

  CHARGE(112 + 112 + 56 + 70);
  m68k_jump_to(c, 0x05B314, 0x059558);
}
