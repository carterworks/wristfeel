#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define REQUIRED_SCRIPT_STEP 2
#define ENTERED_STATE 1

void hand_02AAAA(struct cpu *c)
{
  SYNC(0x02AAAA);

  uint8_t script_step = level_script_step_read();
  if ((int8_t)script_step < REQUIRED_SCRIPT_STEP) {
    m68k_flags_cmp8(c, REQUIRED_SCRIPT_STEP, script_step,
                    (uint8_t)(script_step - REQUIRED_SCRIPT_STEP));
    CHARGE(70 + 112 + 70 + 112);
  } else {
    level_object_state_write(c->a[0], ENTERED_STATE);
    m68k_flags_move8(c, ENTERED_STATE);
    CHARGE(70 + 112 + 56 + 112 + 112);
  }
  m68k_rts(c);
}
