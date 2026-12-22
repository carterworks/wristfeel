#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FIRST_FLAGGED_SUBSTATE 2

void hand_04A054(struct cpu *c)
{
  SYNC(0x04A054);

  uint8_t substate = rd8(c->a[0] + level_object_substate);
  c->d[0] = substate;
  if ((int8_t)substate < FIRST_FLAGGED_SUBSTATE) {
    m68k_flags_cmp8(c, FIRST_FLAGGED_SUBSTATE, substate,
                    (uint8_t)(substate - FIRST_FLAGGED_SUBSTATE));
    CHARGE(28 + 84 + 56 + 56 + 112);
    m68k_rts(c);
    return;
  }

  uint8_t flag_index = (uint8_t)(substate - FIRST_FLAGGED_SUBSTATE);
  m68k_flags_sub8(c, FIRST_FLAGGED_SUBSTATE, substate, flag_index);
  c->d[0] = flag_index;
  c->a[1] = (uint32_t)(int16_t)routine_11c_substate_2_3_flags + flag_index;
  wr8(c->a[1], 0);
  m68k_flags_move8(c, 0);

  CHARGE(28 + 84 + 56 + 70 + 28 + 56 + 56 + 84 + 112);
  m68k_rts(c);
}
