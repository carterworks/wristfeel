#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_045F46(struct cpu *c)
{
  SYNC(0x045F46);

  effect_step_bytes_write(0x03030300);
  scene_3_spawned_flags_write(0);
  scene_3_effect_step_write(0);
  m68k_flags_move16(c, 0);

  CHARGE(168 + 168 + 112 + 112);
  m68k_rts(c);
}
