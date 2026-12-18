#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define ENTERED_STATE 8

void hand_045212(struct cpu *c)
{
  SYNC(0x045212);

  /* One word read covers player_control_mode and player_action_phase. */
  uint16_t player_mode = rd16(player_control_mode);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | player_mode;
  if (player_mode == 0) {
    m68k_flags_move16(c, player_mode);
    CHARGE(70 + 84 + 70 + 112);
  } else {
    level_object_state_write(c->a[0], ENTERED_STATE);
    m68k_flags_move8(c, ENTERED_STATE);
    CHARGE(70 + 84 + 56 + 112 + 112);
  }
  m68k_rts(c);
}
