#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LIMIT_X_MIN_BASE 0x1488
#define LIMIT_X_MIN_RAISED 0x14C8
#define PLAYER_Y_SPLIT 0x0300

void hand_012C06(struct cpu *c)
{
  SYNC(0x012C06);

  object_limit_x_min_write(LIMIT_X_MIN_BASE);
  uint16_t player_y = rd16(player_object + player_object_layout_y);

  if ((int16_t)player_y >= PLAYER_Y_SPLIT) {
    m68k_flags_cmp16(c, PLAYER_Y_SPLIT, player_y, (uint32_t)(player_y - PLAYER_Y_SPLIT));
    CHARGE(70 + 112 + 112 + 70 + 112);
  } else {
    object_limit_x_min_write(LIMIT_X_MIN_RAISED);
    m68k_flags_move16(c, LIMIT_X_MIN_RAISED);
    CHARGE(70 + 112 + 112 + 56 + 112 + 112);
  }
  m68k_rts(c);
}
