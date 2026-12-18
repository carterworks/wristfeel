#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define SLOPE_CLASS_8_STATE 0x21
#define SUBSTATE_COUNTING 1

void hand_0417BC(struct cpu *c)
{
  SYNC(0x0417BC);

  uint32_t player = c->a[1];
  wr8(player + player_object_layout_state, SLOPE_CLASS_8_STATE);
  wr8(player + player_object_layout_substate, 0);
  uint8_t countdown = rd8(c->a[0] + level_object_contact_countdown);
  m68k_flags_logic8(c, countdown);

  if (countdown == 0) {
    CHARGE(70 + 112 + 112 + 84 + 56 + 112);
    m68k_rts(c);
    return;
  }

  wr8(player + player_object_layout_substate, SUBSTATE_COUNTING);
  m68k_flags_move8(c, SUBSTATE_COUNTING);
  CHARGE(70 + 112 + 112 + 84 + 70 + 112 + 112);
  m68k_rts(c);
}
