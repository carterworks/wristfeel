#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define TURNED_FLAG_BIT 0x80

static void negate_velocity(struct cpu *c, uint32_t address)
{
  uint16_t velocity = (uint16_t)rd16(address);
  uint16_t negated = (uint16_t)(0u - velocity);
  wr16(address, negated);
  m68k_flags_sub16(c, velocity, 0, negated);
}

void hand_034FAA(struct cpu *c)
{
  SYNC(0x034FAA);

  uint32_t object = c->a[0];
  uint16_t x = (uint16_t)rd16(object + object_slot_position_x);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | x;
  CHARGE(84 + 84 + 84);
  int armed = routine_4e4_object_x_turn_armed_read(object) != 0;
  uint16_t x_limit = armed ? routine_4e4_object_x_turn_above_read(object)
                           : routine_4e4_object_x_rearm_below_read(object);
  m68k_flags_cmp16(c, x_limit, x, (uint16_t)(x - x_limit));
  int arm;
  if (armed) {
    arm = (int16_t)x <= (int16_t)x_limit;
    CHARGE(56);
    if (arm) {
      CHARGE(56);
    } else {
      CHARGE(70);
    }
  } else {
    arm = (int16_t)x < (int16_t)x_limit;
    CHARGE(70);
    if (arm) {
      CHARGE(70);
    } else {
      CHARGE(56);
    }
  }

  if (arm) {
    object_slot_flags_write(object, (uint8_t)(object_slot_flags_read(object) | TURNED_FLAG_BIT));
    routine_4e4_object_x_turn_armed_write(object, 1);
    m68k_flags_move8(c, 1);
    CHARGE(140 + 112 + 70);
  } else {
    uint16_t velocity_x = object_slot_velocity_x_read(object);
    object_slot_velocity_x_write(object, (uint16_t)(0u - velocity_x));
    c->x = (uint8_t)(velocity_x != 0);
    object_slot_flags_write(object,
                            (uint8_t)(object_slot_flags_read(object) & (0xFFu ^ TURNED_FLAG_BIT)));
    routine_4e4_object_x_turn_armed_write(object, 0);
    m68k_flags_move8(c, 0);
    CHARGE(112 + 140 + 112);
  }

  SYNC(0x034FE0);
  uint16_t y = (uint16_t)rd16(object + object_slot_position_y);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | y;
  CHARGE(84 + 84);
  int rising = (int16_t)object_slot_velocity_y_read(object) < 0;
  uint16_t y_limit = rising ? routine_4e4_object_y_turn_below_read(object)
                            : routine_4e4_object_y_turn_above_read(object);
  m68k_flags_cmp16(c, y_limit, y, (uint16_t)(y - y_limit));
  int turn;
  if (rising) {
    turn = (int16_t)y <= (int16_t)y_limit;
    CHARGE(70 + 84);
    if (turn) {
      CHARGE(56);
    } else {
      CHARGE(70);
    }
  } else {
    turn = (int16_t)y > (int16_t)y_limit;
    CHARGE(56 + 84);
    if (turn) {
      CHARGE(70);
    } else {
      CHARGE(56 + 70);
    }
  }
  if (turn) {
    negate_velocity(c, object + object_slot_velocity_y);
    CHARGE(112);
  }
  CHARGE(112);
  m68k_rts(c);
}
