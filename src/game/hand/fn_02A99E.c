#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

static void negate_velocity(struct cpu *c, uint32_t field)
{
  uint16_t velocity = rd16(field);
  uint16_t reversed = (uint16_t)-velocity;
  wr16(field, reversed);
  m68k_flags_sub16(c, velocity, 0, reversed);
}

void hand_02A99E(struct cpu *c)
{
  SYNC(0x02A99E);

  uint32_t object = c->a[0];
  uint16_t x = rd16(object + object_slot_position_x);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | x;
  int16_t velocity_x = (int16_t)rd16(object + object_slot_velocity_x);
  CHARGE(84 + 84);
  if (velocity_x > 0) {
    uint16_t x_max = rd16(object + patrol_object_x_max);
    m68k_flags_cmp16(c, x_max, x, (uint16_t)(x - x_max));
    CHARGE(56 + 84);
    if ((int16_t)x < (int16_t)x_max) {
      CHARGE(70);
    } else {
      negate_velocity(c, object + object_slot_velocity_x);
      CHARGE(56 + 112 + 70);
    }
  } else {
    uint16_t x_min = rd16(object + patrol_object_x_min);
    m68k_flags_cmp16(c, x_min, x, (uint16_t)(x - x_min));
    CHARGE(70 + 84);
    if ((int16_t)x > (int16_t)x_min) {
      CHARGE(70);
    } else {
      negate_velocity(c, object + object_slot_velocity_x);
      CHARGE(56 + 112);
    }
  }

  SYNC(0x02A9C0);

  uint16_t y = rd16(object + object_slot_position_y);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | y;
  int16_t velocity_y = (int16_t)rd16(object + object_slot_velocity_y);
  CHARGE(84 + 84);
  if (velocity_y > 0) {
    uint16_t y_max = rd16(object + patrol_object_y_max);
    m68k_flags_cmp16(c, y_max, y, (uint16_t)(y - y_max));
    CHARGE(56 + 84);
    if ((int16_t)y < (int16_t)y_max) {
      CHARGE(70 + 112);
      m68k_rts(c);
      return;
    }
    negate_velocity(c, object + object_slot_velocity_y);
    CHARGE(56 + 112);
  } else {
    CHARGE(70);
  }

  uint16_t y_min = rd16(object + patrol_object_y_min);
  m68k_flags_cmp16(c, y_min, y, (uint16_t)(y - y_min));
  CHARGE(84);
  if ((int16_t)y > (int16_t)y_min) {
    CHARGE(70);
  } else {
    negate_velocity(c, object + object_slot_velocity_y);
    CHARGE(56 + 112);
  }
  CHARGE(112);
  m68k_rts(c);
}
