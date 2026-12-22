#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define DIRECTION_BITS 0x0F
#define EIGHTH_TURN_BITS 0xE0
#define AIMING_SUBSTATE 2

void hand_01A26C(struct cpu *c)
{
  SYNC(0x01A26C);

  uint32_t player = c->a[0];
  uint8_t direction = (uint8_t)(pad_state_bytes_held_read(pad1_state) & DIRECTION_BITS);
  c->d[0] = direction;
  int clocks = 0;
  clocks += 28 + 84;

  uint8_t angle;
  if (direction == 0) {
    angle = (uint8_t)(player_object_layout_aim_angle_read(player) & EIGHTH_TURN_BITS);
    player_object_layout_aim_angle_write(player, angle);
    object_angle_target_write(angle);
    clocks += 70 + 140 + 168;
  } else {
    c->a[1] = pad_direction_angle_table;
    angle = rd8(pad_direction_angle_table + direction);
    c->d[2] = (c->d[2] & 0xFFFFFF00u) | angle;
    object_angle_target_write(angle);
    player_object_layout_aim_angle_write(player, angle);
    clocks += 84 + 84 + 98 + 112 + 84;
  }
  player_object_layout_substate_write(player, AIMING_SUBSTATE);
  m68k_flags_move8(c, AIMING_SUBSTATE);
  clocks += 112 + 112;
  CHARGE(clocks);
  m68k_rts(c);
}
