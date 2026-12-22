#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define BASE_SPEED 0xFFE0
#define NO_SHIFT 0
#define SPEED_STEP 0xFFFF

void hand_05666E(struct cpu *c)
{
  SYNC(0x05666E);

  ramp_scroll_base_speed_write(BASE_SPEED);
  ramp_scroll_shift_write(NO_SHIFT);
  ramp_scroll_speed_step_write(SPEED_STEP);
  m68k_flags_move16(c, SPEED_STEP);

  CHARGE(112 + 112 + 112 + 112);
  m68k_rts(c);
}
