#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define MATCH_DISTANCE 0x20

static int16_t axis_distance(struct cpu *c, uint16_t own, uint16_t target)
{
  CHARGE(84 + 84);
  if ((int16_t)own < (int16_t)target) {
    c->x = 1;
    CHARGE(84);
    return (int16_t)(uint16_t)(target - own);
  }
  c->x = (uint8_t)(own < target);
  CHARGE(70);
  return (int16_t)(uint16_t)(own - target);
}

static void set_result(struct cpu *c, uint16_t value)
{
  c->d[0] = (c->d[0] & 0xFFFF0000u) | value;
  m68k_flags_move16(c, value);
}

void hand_031640(struct cpu *c)
{
  SYNC(0x031640);

  uint32_t object = c->a[0];
  uint32_t target = (uint32_t)(int32_t)(int16_t)object_slot_sprite_record_read(object);
  c->a[1] = target;
  CHARGE(84);

  int16_t distance_x = axis_distance(c, rd16(object + object_slot_position_x),
                                     rd16(target + object_slot_position_x));
  CHARGE(56);
  if (distance_x > MATCH_DISTANCE) {
    CHARGE(70 + 56 + 112);
    set_result(c, 0);
    m68k_rts(c);
    return;
  }
  CHARGE(56);

  int16_t distance_y = axis_distance(c, rd16(object + object_slot_position_y),
                                     rd16(target + object_slot_position_y));
  CHARGE(56);
  if (distance_y > MATCH_DISTANCE) {
    CHARGE(70 + 56 + 112);
    set_result(c, 0);
    m68k_rts(c);
    return;
  }
  CHARGE(56 + 56 + 112);
  set_result(c, 1);
  m68k_rts(c);
}
