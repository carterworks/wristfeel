#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FRACTION_BITS 8

static uint32_t scaled_velocity(uint16_t velocity)
{
  return (uint32_t)(int32_t)(int16_t)velocity << FRACTION_BITS;
}

void hand_03FCEE(struct cpu *c)
{
  SYNC(0x03FCEE);

  uint32_t object = c->a[0];
  uint32_t step_x = scaled_velocity(object_slot_velocity_x_read(object));
  c->d[1] = step_x;
  object_03f0_x_fixed_write(object_03f0_x_fixed_read() + step_x);

  uint32_t step_y = scaled_velocity(object_slot_velocity_y_read(object));
  c->d[2] = step_y;
  uint32_t y = object_03f0_y_fixed_read();
  uint32_t moved_y = y + step_y;
  object_03f0_y_fixed_write(moved_y);
  m68k_flags_add32(c, step_y, y, moved_y);

  CHARGE(2 * (84 + 28 + 56 + 112 + 168) + 112);
  m68k_rts(c);
}
