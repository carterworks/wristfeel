#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LAST_STEP 0x0F

void hand_0344BA(struct cpu *c)
{
  SYNC(0x0344BA);

  uint32_t object = c->a[0];
  uint16_t step = level_object_step_read(object);
  if ((int16_t)step < LAST_STEP) {
    m68k_flags_cmp16(c, LAST_STEP, step, (uint16_t)(step - LAST_STEP));
    CHARGE(112 + 70 + 112);
  } else {
    level_object_substate_write(object, 0);
    m68k_flags_move8(c, 0);
    CHARGE(112 + 56 + 112 + 112);
  }
  m68k_rts(c);
}
