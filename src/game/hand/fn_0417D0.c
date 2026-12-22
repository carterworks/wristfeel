#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PLAYER_VALUE 9
#define TOUCH_BIT_0 0x01
#define NEXT_PHASE 1

void hand_0417D0(struct cpu *c)
{
  SYNC(0x0417D0);

  uint32_t object = c->a[0];
  uint32_t player = c->a[1];
  wr8(player + player_object_layout_interaction_mode, 0);
  wr8(player + player_object_layout_substate, PLAYER_VALUE);
  wr8(object + level_object_touch_flags, rd8(object + level_object_touch_flags) & ~TOUCH_BIT_0);

  uint8_t countdown = rd8(object + level_object_contact_countdown);
  uint8_t remaining = (uint8_t)(countdown - 1);
  wr8(object + level_object_contact_countdown, remaining);
  m68k_flags_sub8(c, 1, countdown, remaining);
  if (countdown > 1) {
    CHARGE(70 + 112 + 112 + 140 + 112 + 56 + 112);
    m68k_rts(c);
    return;
  }

  wr8(object + level_object_contact_countdown, 0);
  wr8(object + level_object_phase, NEXT_PHASE);
  m68k_flags_move8(c, NEXT_PHASE);
  CHARGE(70 + 112 + 112 + 140 + 112 + 70 + 112 + 112 + 112);
  m68k_rts(c);
}
