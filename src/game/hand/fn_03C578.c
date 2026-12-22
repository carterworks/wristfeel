#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define DEAD_ZONE 2
#define CHASE_SPEED 0x400

void hand_03C578(struct cpu *c)
{
  SYNC(0x03C578);

  uint32_t object = c->a[0];
  uint16_t target_x = rd16(object_x_fixed);
  uint16_t own_x = (uint16_t)level_object_x_read(object);
  uint16_t offset = (uint16_t)(target_x - own_x);
  /* X holds the borrow of sub.w, then the neg.w that runs after it (always 1, its operand is non-zero). */
  c->x = own_x > target_x;
  c->d[0] = (c->d[0] & 0xFFFF0000u) | offset;
  CHARGE(28 + 84 + 84 + 28);

  uint16_t distance = offset;
  if ((int16_t)offset < 0) {
    distance = (uint16_t)(0 - offset);
    c->x = 1;
    CHARGE(56 + 28);
  } else {
    CHARGE(70);
  }
  c->d[1] = (c->d[1] & 0xFFFF0000u) | distance;
  CHARGE(56);

  uint16_t velocity = 0;
  if ((int16_t)distance <= DEAD_ZONE) {
    CHARGE(70);
  } else {
    velocity = CHASE_SPEED;
    CHARGE(56 + 56 + 28);
    if ((int16_t)offset < 0) {
      velocity = (uint16_t)(0 - CHASE_SPEED);
      c->x = 1;
      CHARGE(56 + 28);
    } else {
      CHARGE(70);
    }
  }
  c->d[2] = velocity;
  object_slot_velocity_x_write(object, velocity);
  m68k_flags_move16(c, velocity);
  CHARGE(84 + 112);
  m68k_rts(c);
}
