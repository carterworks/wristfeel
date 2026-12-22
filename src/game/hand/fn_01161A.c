#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define RISE_SPEED_FIXED 0x18000u
#define STATE_RISEN 0x0C

void hand_01161A(struct cpu *c)
{
  SYNC(0x01161A);

  uint32_t old_y_fixed = rd32(scene_3_moving_y_fixed);
  uint32_t y_fixed = old_y_fixed - RISE_SPEED_FIXED;
  wr32(scene_3_moving_y_fixed, y_fixed);
  c->x = old_y_fixed < RISE_SPEED_FIXED;

  uint16_t y = (uint16_t)rd16(scene_3_moving_y_fixed);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | y;
  wr16(scene_3_moving_y, y);

  uint16_t top = 0x240;
  CHARGE(70 + 224 + 84 + 84 + 56 + 84);
  if (rd8(scene_3_moved_once) != 0) {
    top = 0x210;
    CHARGE(56 + 56);
  } else {
    CHARGE(70);
  }
  c->d[1] = (c->d[1] & 0xFFFF0000u) | top;

  m68k_flags_cmp16(c, top, y, (uint16_t)(y - top));
  CHARGE(28);
  if ((int16_t)y > (int16_t)top) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }

  wr16(scene_3_moving_state, STATE_RISEN);
  m68k_flags_move16(c, STATE_RISEN);
  CHARGE(56 + 112 + 112);
  m68k_rts(c);
}
