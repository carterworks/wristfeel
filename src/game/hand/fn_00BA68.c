#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_00BA68(struct cpu *c)
{
  SYNC(0x00BA68);

  level_effect_state_write(0);
  level_effect_y_velocity_write(0);
  level_effect_counter_write(0);
  m68k_flags_move16(c, 0);

  CHARGE(112 + 112 + 112 + 112);
  m68k_rts(c);
}
