#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LEAP_VELOCITY_Y 0xFB80
#define LEAP_RIGHT 0x0440
#define LEAP_LEFT 0xFBC0
#define SCREEN_MIDDLE_X 0x120
#define OTHER_LEFT_LIMIT 0xF8
#define OTHER_RIGHT_LIMIT 0x148

void hand_02E232(struct cpu *c)
{
  SYNC(0x02E232);

  uint32_t object = c->a[0];
  uint16_t other_x = object_slot_screen_x_read(c->a[1]);
  uint16_t velocity_y = LEAP_VELOCITY_Y;
  uint16_t own_x = object_slot_screen_x_read(object);
  m68k_flags_cmp16(c, SCREEN_MIDDLE_X, own_x, (uint16_t)(own_x - SCREEN_MIDDLE_X));
  CHARGE(84 + 56 + 112);

  uint16_t velocity_x;
  uint16_t other_offset;
  int leap;
  if ((int16_t)own_x >= SCREEN_MIDDLE_X) {
    velocity_x = LEAP_LEFT;
    other_offset = (uint16_t)(other_x - OTHER_RIGHT_LIMIT);
    m68k_flags_sub16(c, OTHER_RIGHT_LIMIT, other_x, other_offset);
    leap = !(other_offset & 0x8000u);
    CHARGE(70 + 56 + 56);
    if (leap) {
      CHARGE(70);
    } else {
      CHARGE(56);
    }
  } else {
    velocity_x = LEAP_RIGHT;
    other_offset = (uint16_t)(other_x - OTHER_LEFT_LIMIT);
    m68k_flags_sub16(c, OTHER_LEFT_LIMIT, other_x, other_offset);
    leap = (other_offset & 0x8000u) != 0;
    CHARGE(56 + 56 + 56);
    if (leap) {
      CHARGE(70);
    } else {
      CHARGE(56 + 70);
    }
  }
  c->d[3] = (c->d[3] & 0xFFFF0000u) | other_offset;

  if (leap) {
    c->d[0] = (c->d[0] & 0xFFFF0000u) | velocity_x;
    c->d[1] = (c->d[1] & 0xFFFF0000u) | velocity_y;
  } else {
    velocity_x = 0;
    velocity_y = 0;
    c->d[0] = 0;
    c->d[1] = 0;
    CHARGE(28 + 28);
  }
  object_slot_velocity_x_write(object, velocity_x);
  object_slot_velocity_y_write(object, velocity_y);
  m68k_flags_move16(c, velocity_y);
  CHARGE(84 + 84 + 112);
  m68k_rts(c);
}
