#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

static uint32_t scaled_velocity(uint16_t velocity)
{
  return (uint32_t)(int32_t)(int16_t)velocity << 8;
}

void hand_0053FC(struct cpu *c)
{
  SYNC(0x0053FC);

  uint32_t object = c->a[0];
  uint32_t velocity_x = scaled_velocity(object_slot_velocity_x_read(object));
  uint32_t velocity_y = scaled_velocity(object_slot_velocity_y_read(object));

  object_slot_position_x_write(object, object_slot_position_x_read(object) + velocity_x);
  uint32_t position_y = object_slot_position_y_read(object);
  uint32_t next_y = position_y + velocity_y;
  object_slot_position_y_write(object, next_y);

  c->d[1] = velocity_x;
  c->d[2] = velocity_y;
  m68k_flags_add32(c, velocity_y, position_y, next_y);
  CHARGE(1008);
  m68k_rts(c);
}
