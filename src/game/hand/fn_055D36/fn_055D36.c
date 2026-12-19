#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define SUBPIXEL_SHIFT 8

void hand_055D36(struct cpu *c)
{
  SYNC(0x055D36);
  uint32_t object = c->a[0];
  uint32_t x = rd32(object + object_slot_position_x);
  uint16_t acceleration_x = rd16(object + timed_child_object_acceleration_x);
  uint16_t velocity_x = (uint16_t)(rd16(object + object_slot_velocity_x) + acceleration_x);
  object_slot_velocity_x_write(object, velocity_x);
  uint32_t step_x = (uint32_t)(int32_t)(int16_t)velocity_x << SUBPIXEL_SHIFT;
  uint32_t moved_x = x + step_x;
  wr32(object + object_slot_position_x, moved_x);
  c->d[1] = moved_x;
  c->d[2] = step_x;
  c->d[3] = (c->d[3] & 0xFFFF0000u) | acceleration_x;
  m68k_flags_move32(c, moved_x);
  /* add.l d2,d1 is the last instruction before the sync that sets X */
  c->x = (uint8_t)(((uint64_t)x + step_x) >> 32);
  CHARGE(112 + 84 + 84 + 28 + 84 + 28 + 56 + 112 + 56 + 112);
  SYNC(0x055D52);

  uint32_t y = rd32(object + object_slot_position_y);
  uint16_t acceleration_y = rd16(object + timed_child_object_acceleration_y);
  uint16_t velocity_y = (uint16_t)(rd16(object + object_slot_velocity_y) + acceleration_y);
  object_slot_velocity_y_write(object, velocity_y);
  uint32_t step_y = (uint32_t)(int32_t)(int16_t)velocity_y << SUBPIXEL_SHIFT;
  uint32_t moved_y = y + step_y;
  wr32(object + object_slot_position_y, moved_y);
  c->d[2] = moved_y;
  c->d[3] = step_y;
  c->d[4] = (c->d[4] & 0xFFFF0000u) | acceleration_y;
  m68k_flags_move32(c, moved_y);
  /* add.l d3,d2 is the last instruction that sets X */
  c->x = (uint8_t)(((uint64_t)y + step_y) >> 32);
  CHARGE(112 + 84 + 84 + 28 + 84 + 28 + 56 + 112 + 56 + 112 + 112);
  m68k_rts(c);
}
