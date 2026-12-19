#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define QUARTER_TURN 0x40
#define HALF_TURN 0x80
#define FACING_BIT 0x01
#define MIRROR_BIT 0x80

void hand_0161C6(struct cpu *c)
{
  SYNC(0x0161C6);

  uint32_t object = c->a[0];
  uint8_t angle = rotating_object_angle_read(object);
  uint8_t from_quarter = (uint8_t)(angle - QUARTER_TURN);
  c->d[0] = from_quarter;
  m68k_flags_sub8(c, QUARTER_TURN, angle, from_quarter);
  CHARGE(28 + 84 + 56);
  if (from_quarter == 0) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }

  m68k_flags_cmp8(c, HALF_TURN, from_quarter, (uint8_t)(from_quarter - HALF_TURN));
  CHARGE(56 + 56);
  if (from_quarter == HALF_TURN) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }

  m68k_flags_logic8(c, from_quarter);
  CHARGE(56 + 28);
  uint8_t facing = object_slot_facing_read(object);
  uint8_t flags = object_slot_flags_read(object);
  if (from_quarter & 0x80) {
    object_slot_facing_write(object, facing & (uint8_t)~FACING_BIT);
    object_slot_flags_write(object, flags & (uint8_t)~MIRROR_BIT);
    CHARGE(56 + 140 + 140 + 70);
  } else {
    object_slot_facing_write(object, facing | FACING_BIT);
    object_slot_flags_write(object, flags | MIRROR_BIT);
    CHARGE(70 + 140 + 140);
  }
  c->z = (uint8_t)((flags & MIRROR_BIT) == 0);
  CHARGE(112);
  m68k_rts(c);
}
