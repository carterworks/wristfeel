#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NEXT_SPAWN_STATE 7

void hand_059584(struct cpu *c)
{
  SYNC(0x059584);

  level_spawn_state_write(NEXT_SPAWN_STATE);
  level_scene_dismiss_flag_write(0);
  m68k_flags_move8(c, 0);
  c->a[4] = story_at_work_text_descriptor;

  CHARGE(112 + 112 + 56 + 70);
  m68k_jump_to(c, 0x05B314, 0x059594);
}
