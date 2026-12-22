#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define QUARTER_TURN 0x40
#define SIDE_BIT 0x01

void hand_01B19C(struct cpu *c)
{
  SYNC(0x01B19C);

  uint32_t object = c->a[0];
  uint8_t angle = rotating_object_angle_read(object);
  uint8_t side_flags = rotating_object_side_flags_read(object);
  uint8_t side_angle;
  if ((int8_t)turn_direction_read() < 0) {
    rotating_object_side_flags_write(object, (uint8_t)(side_flags & ~SIDE_BIT));
    side_angle = (uint8_t)(angle + QUARTER_TURN);
    m68k_flags_add8(c, QUARTER_TURN, angle, side_angle);
    CHARGE(84 + 84 + 56 + 140 + 56 + 84 + 112);
  } else {
    rotating_object_side_flags_write(object, (uint8_t)(side_flags | SIDE_BIT));
    side_angle = (uint8_t)(angle - QUARTER_TURN);
    m68k_flags_sub8(c, QUARTER_TURN, angle, side_angle);
    CHARGE(84 + 84 + 70 + 140 + 56 + 84 + 112);
  }
  c->d[0] = (c->d[0] & 0xFFFFFF00u) | side_angle;
  rotating_object_side_angle_write(object, side_angle);
  m68k_flags_move8(c, side_angle);
  m68k_rts(c);
}
