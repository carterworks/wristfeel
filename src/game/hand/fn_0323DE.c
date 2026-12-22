#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FRACTION_BITS 8

static uint32_t half_step(uint16_t velocity)
{
  return (uint32_t)(((int32_t)(int16_t)velocity >> 1) << FRACTION_BITS);
}

void hand_0323DE(struct cpu *c)
{
  SYNC(0x0323DE);

  uint32_t object = c->a[0];
  uint32_t step_x = half_step(object_slot_velocity_x_read(object));
  uint32_t x = object_slot_position_x_read(object);
  object_slot_position_x_write(object, x - step_x);
  m68k_flags_sub32(c, step_x, x, x - step_x);
  uint16_t velocity_y = object_slot_velocity_y_read(object);
  c->d[0] = (step_x & 0xFFFF0000u) | velocity_y;
  m68k_flags_move16(c, velocity_y);
  CHARGE(84 + 28 + 56 + 14 + 56 + 112 + 168 + 84);

  SYNC(0x0323F0);
  uint32_t step_y = half_step(velocity_y);
  c->d[0] = step_y;
  uint32_t y = object_slot_position_y_read(object);
  object_slot_position_y_write(object, y - step_y);
  m68k_flags_sub32(c, step_y, y, y - step_y);
  CHARGE(28 + 56 + 14 + 56 + 112 + 168 + 112);
  m68k_rts(c);
}
