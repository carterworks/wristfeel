#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LAUNCH_SPEED_X 0x2246
#define LAUNCH_VELOCITY_Y 0xE87D

void hand_02B3A4(struct cpu *c)
{
  SYNC(0x02B3A4);

  uint32_t object = c->a[0];
  uint16_t player_x = rd16(player_object + player_object_layout_x);
  uint16_t own_x = rd16(object + object_slot_position_x);
  int player_on_left = (int16_t)player_x < (int16_t)own_x;
  uint16_t velocity_x = LAUNCH_SPEED_X;
  CHARGE(56 + 84 + 84 + 84 + 112 + 112);

  if (player_on_left) {
    CHARGE(70);
  } else {
    velocity_x = (uint16_t)-LAUNCH_SPEED_X;
    /* X survives from the neg.w, which sets it for any nonzero operand. */
    c->x = 1;
    CHARGE(56 + 28);
  }

  object_slot_velocity_x_write(object, velocity_x);
  object_slot_velocity_y_write(object, LAUNCH_VELOCITY_Y);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | velocity_x;
  c->d[1] = (c->d[1] & 0xFFFF0000u) | player_x;
  m68k_flags_move16(c, LAUNCH_VELOCITY_Y);

  m68k_rts(c);
}
