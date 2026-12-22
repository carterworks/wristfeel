#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define AWAITED_SCRIPT_STEP 1
#define ENTERED_STATE 8

void hand_030302(struct cpu *c)
{
  SYNC(0x030302);

  uint8_t script_step = level_script_step_read();
  if (script_step != AWAITED_SCRIPT_STEP) {
    m68k_flags_cmp8(c, AWAITED_SCRIPT_STEP, script_step,
                    (uint8_t)(script_step - AWAITED_SCRIPT_STEP));
    CHARGE(70 + 112 + 70 + 112);
  } else {
    level_object_state_write(c->a[0], ENTERED_STATE);
    m68k_flags_move8(c, ENTERED_STATE);
    CHARGE(70 + 112 + 56 + 112 + 112);
  }
  m68k_rts(c);
}
